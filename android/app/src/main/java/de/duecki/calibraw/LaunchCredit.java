package de.duecki.calibraw;

import android.app.Activity;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.PopupWindow;
import android.widget.TextView;

/** A skippable cold-launch credit above NativeActivity. Never delays GPU startup. */
final class LaunchCredit {
    private final View decor;
    private final PopupWindow popup;
    private final Runnable present;

    LaunchCredit(Activity activity) {
        float density = activity.getResources().getDisplayMetrics().density;
        FrameLayout cover = new FrameLayout(activity);
        cover.setBackgroundColor(Color.rgb(12, 15, 22));
        LinearLayout block = new LinearLayout(activity);
        block.setGravity(Gravity.CENTER);
        block.setOrientation(LinearLayout.VERTICAL);
        ImageView logo = new ImageView(activity);
        logo.setImageResource(R.drawable.lukon_lab);
        GradientDrawable mask = new GradientDrawable();
        mask.setColor(Color.BLACK);
        mask.setCornerRadius(26 * density);
        logo.setBackground(mask);
        logo.setClipToOutline(true);
        int edge = Math.round(112 * density);
        block.addView(logo, edge, edge);
        TextView brand = new TextView(activity);
        brand.setGravity(Gravity.CENTER);
        brand.setSingleLine(true);
        brand.setText(R.string.app_name);
        brand.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        brand.setTextSize(25);
        brand.setTextColor(Color.WHITE);
        brand.setPadding(0, Math.round(18 * density), 0, 0);
        int wrap = ViewGroup.LayoutParams.WRAP_CONTENT;
        int fill = ViewGroup.LayoutParams.MATCH_PARENT;
        // Leave room for the full wordmark even when it is wider than the logo.
        block.addView(brand, fill, wrap);
        cover.addView(block, new FrameLayout.LayoutParams(fill, wrap, Gravity.CENTER));
        TextView thanks = new TextView(activity);
        thanks.setGravity(Gravity.CENTER);
        thanks.setText(R.string.upstream_thanks);
        thanks.setTextSize(13);
        thanks.setTextColor(Color.rgb(187, 198, 214));
        thanks.setLineSpacing(4 * density, 1);
        FrameLayout.LayoutParams footer = new FrameLayout.LayoutParams(fill, wrap, Gravity.BOTTOM);
        footer.bottomMargin = Math.round(46 * density);
        cover.addView(thanks, footer);
        // NativeActivity hands the main window surface to Vulkan. Draw in a
        // separate, non-focusable window so the editor can present underneath.
        decor = activity.getWindow().getDecorView();
        popup = new PopupWindow(cover, fill, fill, false);
        popup.setAnimationStyle(0);
        cover.setOnClickListener(view -> dismiss());
        present = () -> {
            if (!decor.isAttachedToWindow() || activity.isFinishing() || activity.isDestroyed()) {
                return;
            }
            popup.showAtLocation(decor, Gravity.CENTER, 0, 0);
            cover.postDelayed(() -> {
                if (popup.isShowing()) {
                    cover.animate().alpha(0f).setDuration(220).withEndAction(this::dismiss).start();
                }
            }, 1580);
        };
        decor.post(present);
    }

    void dismiss() {
        decor.removeCallbacks(present);
        popup.dismiss();
    }
}
