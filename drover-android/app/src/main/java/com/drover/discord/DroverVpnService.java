package com.drover.discord;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.content.Intent;
import android.net.VpnService;
import android.os.ParcelFileDescriptor;
import android.util.Log;

import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.nio.ByteBuffer;
import java.nio.channels.DatagramChannel;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Local VpnService. Routes ONLY Discord's voice-server range (66.22.192.0/18)
 * through this on-device forwarder; everything else Discord does (login, chat,
 * CDN over TCP) stays on the normal connection untouched. For each new UDP voice
 * flow it sends Drover's unblock prelude (optional custom bytes, then 0x00, 0x01,
 * then a short pause) before the real packets, to get past voice DPI blocking.
 *
 * No root, no proxy server. The phone shows a VPN key icon because Android only
 * lets an app touch another app's packets through VpnService.
 */
public class DroverVpnService extends VpnService {
    static final String TAG = "Drover";
    public static final String ACTION_STOP = "com.drover.discord.STOP";

    // Discord voice servers. Add more ranges here if needed.
    private static final String VOICE_NET = "66.22.192.0";
    private static final int VOICE_PREFIX = 18;

    // The trick: sent once per new flow before the real first packet.
    private static boolean TRICK = true;
    private static boolean ANY_SIZE = false;   // apply to the first packet of any size
    private static byte[] CUSTOM = new byte[0]; // optional extra first packet
    private static final int DISCOVERY_LEN = 74;

    private ParcelFileDescriptor vpn;
    private Thread worker;
    private volatile boolean running = false;
    private FileOutputStream out;             // writes back into the TUN
    private final Object writeLock = new Object();
    private final Map<String, Flow> flows = new ConcurrentHashMap<>();

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent != null && ACTION_STOP.equals(intent.getAction())) {
            stopEverything();
            return START_NOT_STICKY;
        }
        if (intent != null) {
            TRICK = intent.getBooleanExtra("trick", true);
            ANY_SIZE = intent.getBooleanExtra("anySize", false);
            CUSTOM = parseHex(intent.getStringExtra("customHex"));
        }
        if (running) return START_STICKY;
        startForeground(1, buildNotification());
        if (!establish()) { stopSelf(); return START_NOT_STICKY; }
        running = true;
        worker = new Thread(this::runLoop, "drover-tun");
        worker.start();
        return START_STICKY;
    }

    private boolean establish() {
        try {
            Builder b = new Builder();
            b.setSession("Drover (Discord voice)");
            b.setMtu(1500);
            b.addAddress("10.111.0.2", 32);
            b.addRoute(VOICE_NET, VOICE_PREFIX); // ONLY Discord voice goes through us
            try {
                b.addAllowedApplication("com.discord");      // stable Discord
            } catch (Exception e) {
                Log.w(TAG, "Discord not found as com.discord: " + e);
            }
            try { b.addAllowedApplication("com.discord.canary"); } catch (Exception ignore) {}
            b.setBlocking(true);
            vpn = b.establish();
            if (vpn == null) { Log.e(TAG, "establish() returned null"); return false; }
            out = new FileOutputStream(vpn.getFileDescriptor());
            return true;
        } catch (Exception e) {
            Log.e(TAG, "establish failed", e);
            return false;
        }
    }

    private void runLoop() {
        FileInputStream in = new FileInputStream(vpn.getFileDescriptor());
        byte[] buf = new byte[32767];
        try {
            while (running) {
                int n = in.read(buf);
                if (n <= 0) { Thread.sleep(5); continue; }
                handlePacket(buf, n);
            }
        } catch (Exception e) {
            if (running) Log.e(TAG, "tun loop ended", e);
        }
    }

    // Parse an outbound IPv4/UDP packet from Discord and forward its payload.
    private void handlePacket(byte[] p, int len) {
        if (len < 28) return;
        int version = (p[0] & 0xF0) >> 4;
        if (version != 4) return;                 // IPv6 not routed to us
        int ihl = (p[0] & 0x0F) * 4;
        if (ihl < 20 || len < ihl + 8) return;
        int proto = p[9] & 0xFF;
        if (proto != 17) return;                  // UDP only

        int srcIp = readInt(p, 12), dstIp = readInt(p, 16);
        int srcPort = readShort(p, ihl), dstPort = readShort(p, ihl + 2);
        int udpLen = readShort(p, ihl + 4);
        int dataOff = ihl + 8, dataLen = udpLen - 8;
        if (dataLen < 0 || dataOff + dataLen > len) { dataLen = len - dataOff; }

        String key = srcPort + ">" + dstIp + ":" + dstPort;
        Flow f = flows.get(key);
        try {
            if (f == null) {
                f = new Flow(srcIp, srcPort, dstIp, dstPort);
                flows.put(key, f);
                f.start();
                if (TRICK && (ANY_SIZE || dataLen == DISCOVERY_LEN)) {
                    if (CUSTOM.length > 0) f.send(CUSTOM, CUSTOM.length);
                    f.send(new byte[]{0}, 1);
                    f.send(new byte[]{1}, 1);
                    Thread.sleep(50);
                }
            }
            f.touch();
            f.send(p, dataOff, dataLen);
        } catch (Exception e) {
            Log.w(TAG, "forward failed: " + e);
            flows.remove(key);
        }
    }

    /** One UDP voice flow: a protected socket to the server + a reader thread. */
    private class Flow {
        final int srcIp, srcPort, dstIp, dstPort;
        final DatagramChannel ch;
        volatile long lastSeen;
        Thread reader;

        Flow(int srcIp, int srcPort, int dstIp, int dstPort) throws Exception {
            this.srcIp = srcIp; this.srcPort = srcPort; this.dstIp = dstIp; this.dstPort = dstPort;
            ch = DatagramChannel.open();
            protect(ch.socket());                 // keep this socket off the VPN (no loop)
            ch.connect(new InetSocketAddress(intToInet(dstIp), dstPort));
            lastSeen = System.currentTimeMillis();
        }

        void start() {
            reader = new Thread(() -> {
                ByteBuffer rb = ByteBuffer.allocate(32767);
                try {
                    while (running) {
                        rb.clear();
                        int n = ch.read(rb);
                        if (n <= 0) break;
                        lastSeen = System.currentTimeMillis();
                        byte[] data = new byte[n];
                        rb.flip(); rb.get(data);
                        writeBack(data);
                    }
                } catch (Exception ignore) {
                } finally {
                    flows.values().remove(this);
                    try { ch.close(); } catch (Exception ignore) {}
                }
            }, "drover-flow");
            reader.setDaemon(true);
            reader.start();
        }

        void send(byte[] b, int off, int l) throws Exception { ch.write(ByteBuffer.wrap(b, off, l)); }
        void send(byte[] b, int l) throws Exception { send(b, 0, l); }
        void touch() { lastSeen = System.currentTimeMillis(); }

        // Build an IPv4/UDP packet: server -> Discord, and inject it into the TUN.
        void writeBack(byte[] payload) throws Exception {
            int total = 20 + 8 + payload.length;
            byte[] pkt = new byte[total];
            pkt[0] = 0x45;                           // IPv4, IHL 5
            writeShort(pkt, 2, total);
            pkt[6] = 0x40;                           // Don't Fragment
            pkt[8] = 64;                             // TTL
            pkt[9] = 17;                             // UDP
            writeInt(pkt, 12, dstIp);                // src = voice server
            writeInt(pkt, 16, srcIp);                // dst = Discord's TUN address
            writeShort(pkt, 10, 0);
            writeShort(pkt, 10, ipChecksum(pkt, 0, 20));
            int u = 20;
            writeShort(pkt, u, dstPort);             // src port = server
            writeShort(pkt, u + 2, srcPort);         // dst port = Discord
            writeShort(pkt, u + 4, 8 + payload.length);
            System.arraycopy(payload, 0, pkt, u + 8, payload.length);
            writeShort(pkt, u + 6, 0);
            int c = udpChecksum(dstIp, srcIp, pkt, u, 8 + payload.length);
            writeShort(pkt, u + 6, c == 0 ? 0xFFFF : c);
            synchronized (writeLock) { out.write(pkt, 0, total); out.flush(); }
        }
    }

    // ---- idle cleanup ----
    { new Thread(() -> {
        while (true) {
            try { Thread.sleep(30000); } catch (InterruptedException e) { return; }
            long now = System.currentTimeMillis();
            for (Map.Entry<String, Flow> e : flows.entrySet())
                if (now - e.getValue().lastSeen > 120000) {
                    try { e.getValue().ch.close(); } catch (Exception ignore) {}
                    flows.remove(e.getKey());
                }
        }
    }, "drover-janitor").start(); }

    private void stopEverything() {
        running = false;
        for (Flow f : flows.values()) try { f.ch.close(); } catch (Exception ignore) {}
        flows.clear();
        try { if (vpn != null) vpn.close(); } catch (Exception ignore) {}
        stopForeground(true);
        stopSelf();
    }

    @Override public void onDestroy() { running = false; super.onDestroy(); }

    // ---- helpers ----
    private static int readShort(byte[] b, int o) { return ((b[o] & 0xFF) << 8) | (b[o + 1] & 0xFF); }
    private static int readInt(byte[] b, int o) { return ((b[o] & 0xFF) << 24) | ((b[o+1] & 0xFF) << 16) | ((b[o+2] & 0xFF) << 8) | (b[o+3] & 0xFF); }
    private static void writeShort(byte[] b, int o, int v) { b[o] = (byte)(v >> 8); b[o+1] = (byte)v; }
    private static void writeInt(byte[] b, int o, int v) { b[o]=(byte)(v>>24); b[o+1]=(byte)(v>>16); b[o+2]=(byte)(v>>8); b[o+3]=(byte)v; }

    private static InetAddress intToInet(int ip) throws Exception {
        return InetAddress.getByAddress(new byte[]{(byte)(ip>>24),(byte)(ip>>16),(byte)(ip>>8),(byte)ip});
    }
    private static int ipChecksum(byte[] b, int off, int len) {
        long s = 0;
        for (int i = 0; i < len; i += 2) s += ((b[off+i] & 0xFF) << 8) | (b[off+i+1] & 0xFF);
        while ((s >> 16) != 0) s = (s & 0xFFFF) + (s >> 16);
        return (int)(~s & 0xFFFF);
    }
    private static int udpChecksum(int srcIp, int dstIp, byte[] b, int off, int len) {
        long s = 0;
        s += (srcIp >>> 16) & 0xFFFF; s += srcIp & 0xFFFF;
        s += (dstIp >>> 16) & 0xFFFF; s += dstIp & 0xFFFF;
        s += 17; s += len;
        for (int i = 0; i < len - 1; i += 2) s += ((b[off+i] & 0xFF) << 8) | (b[off+i+1] & 0xFF);
        if ((len & 1) != 0) s += (b[off+len-1] & 0xFF) << 8;
        while ((s >> 16) != 0) s = (s & 0xFFFF) + (s >> 16);
        return (int)(~s & 0xFFFF);
    }
    private static byte[] parseHex(String s) {
        if (s == null) return new byte[0];
        StringBuilder sb = new StringBuilder();
        for (char c : s.toCharArray()) if (Character.digit(c, 16) >= 0) sb.append(c);
        String h = sb.toString();
        if (h.length() % 2 == 1) h = h.substring(0, h.length() - 1);
        byte[] out = new byte[h.length() / 2];
        for (int i = 0; i < out.length; i++) out[i] = (byte) Integer.parseInt(h.substring(i*2, i*2+2), 16);
        return out;
    }

    private Notification buildNotification() {
        String id = "drover";
        NotificationManager nm = getSystemService(NotificationManager.class);
        nm.createNotificationChannel(new NotificationChannel(id, "Drover", NotificationManager.IMPORTANCE_LOW));
        return new Notification.Builder(this, id)
                .setContentTitle("Drover: Discord voice unblock on")
                .setContentText("Only Discord voice is routed. Tap the app to stop.")
                .setSmallIcon(android.R.drawable.stat_sys_data_bluetooth)
                .setOngoing(true).build();
    }
}
