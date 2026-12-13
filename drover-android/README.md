# Drover for Android — Discord voice unblock (no root, no server)

An Android app that unblocks Discord voice with **no root** and **no proxy/VPN server**. It uses Android's local `VpnService` to capture **only Discord's voice-server traffic** (the `66.22.192.0/18` range), applies Drover's unblock trick to each new voice connection on-device, and forwards it straight out. Everything else — your other apps, and even Discord's own chat/login/CDN — stays on your normal connection, untouched.

**About the "VPN" icon:** Android shows a VPN key icon whenever an app uses `VpnService`. That's unavoidable — it's the *only* way a non-rooted app is allowed to touch another app's packets. There is **no server involved**; everything happens on your phone.

## Build it (Android Studio — easiest)
1. Install **Android Studio** (free) on a computer.
2. **File → Open** and select this `drover-android` folder. Let it sync (it downloads the Android build tools automatically the first time, which needs internet).
3. Plug in your Android phone with **USB debugging** on (Settings → Developer options), or use any phone you can install to.
4. Press **Run** (the green ▶). It builds and installs the app on the phone.

Command-line alternative (if you have the Android SDK): from this folder run `gradle assembleDebug` (Android Studio can generate the `gradlew` wrapper for you), then install `app/build/outputs/apk/debug/app-debug.apk` with `adb install`.

## Use it
1. Open the **Drover** app on the phone.
2. Tap **Start**. Android shows a VPN consent dialog once — tap **OK**. (That's the local VpnService; no server.)
3. Open **Discord** and join a voice call.
4. To turn it off, open Drover and tap **Stop**.

Options on the screen:
- **Aggressive mode** — applies the trick to every new flow, not just the voice "discovery" packet. Try this if normal mode doesn't help.
- **Custom first packet (hex)** — same idea as Drover's `drover-packet.bin`; leave blank unless you have a specific one.

## Honest limits
- **This is a build-it-yourself project, not a finished APK.** I can't produce a signed, installable APK or test it here, so you build it in Android Studio.
- **I verified the packet engine** (the IP/UDP parsing and checksums) against known reference values. I could **not** test the running app against a real phone, real Discord, or your ISP's blocking.
- **Voice (UDP) is the hardest thing to unblock.** If calls still cut out around the 15-second mark even with this, the trick simply isn't defeating your ISP's voice blocking — and at that point there is no fix that avoids both a VPN and a proxy server. That's the ceiling, same as on the computer.
- Routes only `66.22.192.0/18` (Discord's main voice range) and only the `com.discord` app. If Discord uses a voice server outside that range, add the range in `DroverVpnService.java` (`VOICE_NET` / `VOICE_PREFIX`) and rebuild.
- Android 10+ (minSdk 29).

## How it works (for reference)
`DroverVpnService` builds a per-app TUN that only Discord uses and into which only the voice IP range is routed. It reads each outbound IPv4/UDP packet, opens a `protect()`ed socket to the real voice server (so it doesn't loop back through the VPN), sends the unblock prelude (optional custom bytes, then `0x00`, `0x01`, then a 50 ms pause) on the first packet of a flow, then forwards traffic both ways, rebuilding IP/UDP headers and checksums for the return path.
