package cn.ccdesk.android;

import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.drawable.Drawable;

/** 以统一尺寸渲染手机导航和会话行的线性图标。 */
final class MobileLineIcon extends Drawable {
    enum Mark { WORKBENCH, PROJECT, DEVICE, SETTINGS, SEARCH, SESSION, BACK, PLAY, HISTORY, EDIT, CLOSE, ARCHIVE, RESTORE }
    private final Mark mark;
    private final int size;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);

    MobileLineIcon(Mark mark, int size, int color) {
        this.mark = mark;
        this.size = size;
        paint.setColor(color);
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(1.7f);
        paint.setStrokeCap(Paint.Cap.ROUND);
        paint.setStrokeJoin(Paint.Join.ROUND);
    }

    @Override public int getIntrinsicWidth() { return size; }
    @Override public int getIntrinsicHeight() { return size; }
    @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
    @Override public void setAlpha(int alpha) { paint.setAlpha(alpha); invalidateSelf(); }
    @Override public void setColorFilter(ColorFilter filter) { paint.setColorFilter(filter); invalidateSelf(); }

    @Override public void draw(Canvas canvas) {
        if (getBounds().isEmpty()) return;
        int saved = canvas.save();
        canvas.translate(getBounds().left, getBounds().top);
        canvas.scale(getBounds().width() / 24f, getBounds().height() / 24f);
        switch (mark) {
            case WORKBENCH:
            case SESSION:
                rounded(canvas, 3, 5, 21, 19);
                line(canvas, 7, 9, 10, 12);
                line(canvas, 10, 12, 7, 15);
                line(canvas, 13, 15, 17, 15);
                break;
            case PROJECT:
                rounded(canvas, 3, 8, 21, 19);
                line(canvas, 3, 10, 3, 6);
                line(canvas, 3, 6, 10, 6);
                line(canvas, 10, 6, 12, 8);
                break;
            case DEVICE:
                rounded(canvas, 3, 4, 21, 16);
                line(canvas, 12, 16, 12, 20);
                line(canvas, 8, 20, 16, 20);
                break;
            case SETTINGS:
                divider(canvas, 6, 9);
                divider(canvas, 12, 15);
                divider(canvas, 18, 10);
                break;
            case SEARCH:
                canvas.drawCircle(10, 10, 5.7f, paint);
                line(canvas, 14.5f, 14.5f, 20, 20);
                break;
            case BACK:
                line(canvas, 15, 6, 9, 12);
                line(canvas, 9, 12, 15, 18);
                break;
            case PLAY:
                line(canvas, 6, 4, 19, 12);
                line(canvas, 19, 12, 6, 20);
                line(canvas, 6, 20, 6, 4);
                break;
            case HISTORY:
                canvas.drawCircle(12, 12, 8, paint);
                line(canvas, 12, 7, 12, 12);
                line(canvas, 12, 12, 16, 14);
                break;
            case EDIT:
                line(canvas, 4, 16, 16, 4);
                line(canvas, 16, 4, 20, 8);
                line(canvas, 20, 8, 8, 20);
                line(canvas, 8, 20, 4, 20);
                line(canvas, 4, 20, 4, 16);
                break;
            case CLOSE:
                line(canvas, 6, 6, 18, 18);
                line(canvas, 18, 6, 6, 18);
                break;
            case ARCHIVE:
                rounded(canvas, 3, 4, 21, 9);
                rounded(canvas, 5, 9, 19, 20);
                line(canvas, 10, 13, 14, 13);
                break;
            case RESTORE:
                line(canvas, 4, 11, 8, 7);
                line(canvas, 4, 11, 8, 15);
                line(canvas, 4, 11, 14, 11);
                canvas.drawArc(10, 11, 20, 21, -90, 180, false, paint);
                break;
        }
        canvas.restoreToCount(saved);
    }

    private void rounded(Canvas canvas, float l, float t, float r, float b) {
        canvas.drawRoundRect(l, t, r, b, 2, 2, paint);
    }

    private void divider(Canvas canvas, int y, int x) {
        line(canvas, 4, y, x - 2, y);
        canvas.drawCircle(x, y, 2, paint);
        line(canvas, x + 2, y, 20, y);
    }

    private void line(Canvas canvas, float x1, float y1, float x2, float y2) {
        canvas.drawLine(x1, y1, x2, y2, paint);
    }
}