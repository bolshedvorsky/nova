/* mouse.c - move/click the macOS cursor (CGEvent). Used by scripts/mouse.sh to drive the Nova VM window.
 * usage: mouse x0 y0 x1 y1 steps [click|dclick|none]   (host screen points) */
#include <ApplicationServices/ApplicationServices.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static void click(CGPoint p) {
    CGEventRef d = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseDown, p, kCGMouseButtonLeft);
    CGEventRef u = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseUp, p, kCGMouseButtonLeft);
    CGEventPost(kCGHIDEventTap, d); usleep(60000); CGEventPost(kCGHIDEventTap, u); usleep(120000);
    CFRelease(d); CFRelease(u);
}

int main(int argc, char **argv) {
    if (argc < 6) return 2;
    double x0 = atof(argv[1]), y0 = atof(argv[2]), x1 = atof(argv[3]), y1 = atof(argv[4]); int n = atoi(argv[5]);
    const char *act = argc > 6 ? argv[6] : "none";
    if (n < 1) n = 1;
    for (int i = 0; i <= n; i++) {                       /* glide, so the guest sees motion events and not a jump */
        CGPoint p = CGPointMake(x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * i / n);
        CGEventRef e = CGEventCreateMouseEvent(NULL, kCGEventMouseMoved, p, kCGMouseButtonLeft);
        CGEventPost(kCGHIDEventTap, e); CFRelease(e); usleep(25000);
    }
    CGPoint end = CGPointMake(x1, y1);
    if (!strcmp(act, "click")) click(end);
    if (!strcmp(act, "dclick")) { click(end); click(end); }
    return 0;
}
