package com.drover.discord;

import android.app.Activity;
import android.content.Intent;
import android.net.VpnService;
import android.os.Bundle;
import android.view.View;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.TextView;

public class MainActivity extends Activity {
    private static final int REQ_VPN = 1;

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        setContentView(R.layout.activity_main);

        Button start = findViewById(R.id.start);
        Button stop = findViewById(R.id.stop);
        TextView status = findViewById(R.id.status);

        start.setOnClickListener(v -> {
            Intent prep = VpnService.prepare(this); // shows Android's VPN consent once
            if (prep != null) startActivityForResult(prep, REQ_VPN);
            else onActivityResult(REQ_VPN, RESULT_OK, null);
        });

        stop.setOnClickListener(v -> {
            Intent i = new Intent(this, DroverVpnService.class).setAction(DroverVpnService.ACTION_STOP);
            startService(i);
            status.setText("Stopped.");
        });
    }

    @Override
    protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        if (req == REQ_VPN && res == RESULT_OK) {
            CheckBox anySize = findViewById(R.id.anySize);
            EditText custom = findViewById(R.id.custom);
            Intent i = new Intent(this, DroverVpnService.class)
                    .putExtra("trick", true)
                    .putExtra("anySize", anySize.isChecked())
                    .putExtra("customHex", custom.getText().toString());
            startForegroundService(i);
            ((TextView) findViewById(R.id.status)).setText(
                "Running. Only Discord voice is routed. Open Discord and join a call.");
        }
    }
}
