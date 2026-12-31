// Included only by the Xvfb input test. Model an application titlebar and resize handle.
#include <linux/input-event-codes.h>
#include <stdio.h>
#ifdef NOVA_INPUT_TEST
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#endif
static int local_x = -1, local_y = -1, down, key_received, width, height;
static int keyboard_enters;
#ifdef NOVA_QMP_TEST
static int shift_down, modifiers_depressed;
#endif
static uint32_t last_press_serial;
static struct xdg_toplevel *test_top;

static void point(wl_fixed_t x, wl_fixed_t y) {
    local_x = wl_fixed_to_int(x);
    local_y = wl_fixed_to_int(y);
}
static void pointer_enter(void *data, struct wl_pointer *p, uint32_t serial, struct wl_surface *s,
                          wl_fixed_t x, wl_fixed_t y) { point(x, y); }
static void pointer_leave(void *data, struct wl_pointer *p, uint32_t serial, struct wl_surface *s) {
    local_x = local_y = -1;
}
static void motion(void *data, struct wl_pointer *p, uint32_t time, wl_fixed_t x, wl_fixed_t y) { point(x, y); }
static void button(void *data, struct wl_pointer *p, uint32_t serial, uint32_t time, uint32_t code, uint32_t state) {
    down = (state == WL_POINTER_BUTTON_STATE_PRESSED);
    if (down) last_press_serial = serial;
    if (down && code == BTN_LEFT && !getenv("NOVA_CHECK_MOVE_ISOLATION"))
        xdg_toplevel_move(data, seat, serial);
    if (down && code == BTN_RIGHT) xdg_toplevel_resize(data, seat, serial, XDG_TOPLEVEL_RESIZE_EDGE_BOTTOM_RIGHT);
}
static void map(void *data, struct wl_keyboard *k, uint32_t format, int32_t fd, uint32_t size) { close(fd); }
static void key_enter(void *data, struct wl_keyboard *k, uint32_t serial, struct wl_surface *s, struct wl_array *keys) {
    keyboard_enters++;
}
static void key_leave(void *data, struct wl_keyboard *k, uint32_t serial, struct wl_surface *s) {}
static void key(void *data, struct wl_keyboard *k, uint32_t serial, uint32_t time, uint32_t code, uint32_t state) {
    if (code == KEY_A && state == WL_KEYBOARD_KEY_STATE_PRESSED) key_received = 1;
#ifdef NOVA_QMP_TEST
    if (code == KEY_LEFTSHIFT) shift_down = (state == WL_KEYBOARD_KEY_STATE_PRESSED);
#endif
}
static void mods(void *data, struct wl_keyboard *k, uint32_t serial, uint32_t depressed, uint32_t latched,
                 uint32_t locked, uint32_t group) {
#ifdef NOVA_QMP_TEST
    modifiers_depressed = depressed != 0;
#endif
}
static void size(void *data, struct xdg_toplevel *top, int32_t w, int32_t h, struct wl_array *states) {
    width = w;
    height = h;
}
static void bind_input(struct xdg_toplevel *top) {
    test_top = top;
    static const struct wl_pointer_listener pointer = {
        .enter = pointer_enter, .leave = pointer_leave, .motion = motion, .button = button,
    };
    static const struct wl_keyboard_listener keyboard = {
        .keymap = map, .enter = key_enter, .leave = key_leave, .key = key, .modifiers = mods,
    };
    static const struct xdg_toplevel_listener top_events = {.configure = size};
    wl_pointer_add_listener(wl_seat_get_pointer(seat), &pointer, top);
    wl_keyboard_add_listener(wl_seat_get_keyboard(seat), &keyboard, NULL);
    xdg_toplevel_add_listener(top, &top_events, NULL);
}

#ifdef NOVA_QMP_TEST
static void stage(const char *name) {
    printf("NOVA_INPUT_STAGE %s\n", name);
    fflush(stdout);
}
static void check_input(struct wl_display *display, struct wl_surface *surface) {
    stage("point");
    while (local_x <= 0 || local_y <= 0) assert(wl_display_dispatch(display) >= 0);
    int original_x = local_x, original_y = local_y;
    stage("move");
    while (!down) assert(wl_display_dispatch(display) >= 0);
    assert(wl_display_roundtrip(display) >= 0);
    stage("move-drag");
    while (down) assert(wl_display_dispatch(display) >= 0);
    assert(wl_display_roundtrip(display) >= 0);
    assert(wl_display_roundtrip(display) >= 0);
    assert(abs(local_x - original_x) <= 1 && abs(local_y - original_y) <= 1);
    stage("resize");
    while (!down || !key_received) assert(wl_display_dispatch(display) >= 0);
    assert(wl_display_roundtrip(display) >= 0);
    stage("resize-drag");
    while (width <= 96 || height <= 96) assert(wl_display_dispatch(display) >= 0);
    assert(wl_display_roundtrip(display) >= 0);
    attach(surface, width, height);
    while (!presented) assert(wl_display_dispatch(display) >= 0);
    stage("release");
    while (down) assert(wl_display_dispatch(display) >= 0);
    int enters_before_restore = keyboard_enters;
    xdg_toplevel_set_minimized(test_top);
    assert(wl_display_roundtrip(display) >= 0);
    stage("minimized");
    while (keyboard_enters <= enters_before_restore) assert(wl_display_dispatch(display) >= 0);
    key_received = 0;
    stage("restored");
    while (!key_received) assert(wl_display_dispatch(display) >= 0);
    int enters_before_vt = keyboard_enters;
    key_received = 0;
    stage("vt");
    while (!key_received) assert(wl_display_dispatch(display) >= 0);
    assert(keyboard_enters > enters_before_vt);
    stage("hotplug-grab");
    while (!down) assert(wl_display_dispatch(display) >= 0);
    assert(wl_display_roundtrip(display) >= 0);
    stage("hotplug-unplug");
    while (down) assert(wl_display_dispatch(display) >= 0);
    stage("hotplug-return");
    while (!down) assert(wl_display_dispatch(display) >= 0);
    assert(wl_display_roundtrip(display) >= 0);
    stage("hotplug-release");
    while (down) assert(wl_display_dispatch(display) >= 0);
    stage("hotplug-shift");
    while (!shift_down || !modifiers_depressed) assert(wl_display_dispatch(display) >= 0);
    stage("hotplug-keyboard");
    while (shift_down || modifiers_depressed) assert(wl_display_dispatch(display) >= 0);
    key_received = 0;
    stage("hotplug-type");
    while (!key_received) assert(wl_display_dispatch(display) >= 0);
    assert(output_width == 1280 && output_height == 800);
    int enters_before_modeset = keyboard_enters;
    xdg_toplevel_set_minimized(test_top);
    assert(wl_display_roundtrip(display) >= 0);
    stage("mode-switch");
    while (output_width != 1024 || output_height != 768)
        assert(wl_display_dispatch(display) >= 0);
    stage("mode-minimized");
    while (keyboard_enters <= enters_before_modeset) assert(wl_display_dispatch(display) >= 0);
    key_received = 0;
    stage("mode-restored");
    while (!key_received) assert(wl_display_dispatch(display) >= 0);
    key_received = 0;
    stage("close");
    while (!key_received) assert(wl_display_dispatch(display) >= 0);
    puts("NOVA_INPUT_CHECK_OK");
    fflush(stdout);
}
#else
static void expect_pixel_at(Display *host, Window view, int x, int y, unsigned long color) {
    for (int attempt = 0; attempt < 100; ++attempt) {
        XImage *image = XGetImage(host, view, x, y, 1, 1, AllPlanes, ZPixmap);
        assert(image);
        int correct = (XGetPixel(image, 0, 0) & 0xffffff) == color;
        XDestroyImage(image);
        if (correct) return;
        usleep(10000);
    }
    assert(!"unexpected framebuffer pixel");
}

static void expect_pixel(Display *host, Window view, unsigned long color) {
    expect_pixel_at(host, view, 265, 224, color);
}

struct peer_globals {
    struct wl_compositor *compositor;
    struct wl_shm *shm;
    struct wl_seat *seat;
    struct xdg_wm_base *shell;
};

static void peer_global(void *data, struct wl_registry *registry, uint32_t id,
                        const char *name, uint32_t version) {
    struct peer_globals *peer = data;
    if (!strcmp(name, "wl_compositor"))
        peer->compositor = wl_registry_bind(registry, id, &wl_compositor_interface, 1);
    if (!strcmp(name, "wl_shm"))
        peer->shm = wl_registry_bind(registry, id, &wl_shm_interface, 1);
    if (!strcmp(name, "wl_seat")) {
        peer->seat = wl_registry_bind(registry, id, &wl_seat_interface, 1);
        wl_seat_add_listener(peer->seat, &seat_events, NULL);
    }
    if (!strcmp(name, "xdg_wm_base"))
        peer->shell = wl_registry_bind(registry, id, &xdg_wm_base_interface, 1);
}

static void check_move_isolation(struct wl_display *display) {
    struct wl_display *other = wl_display_connect(NULL);
    assert(other);
    struct peer_globals peer = {0};
    static const struct wl_registry_listener listener = {peer_global, removed};
    wl_registry_add_listener(wl_display_get_registry(other), &listener, &peer);
    assert(wl_display_roundtrip(other) >= 0 && peer.compositor && peer.shm && peer.seat && peer.shell);
    struct wl_surface *surface = wl_compositor_create_surface(peer.compositor);
    struct xdg_surface *xdg = xdg_wm_base_get_xdg_surface(peer.shell, surface);
    xdg_surface_add_listener(xdg, &config, NULL);
    struct xdg_toplevel *window = xdg_surface_get_toplevel(xdg);
    configured = 0;
    wl_surface_commit(surface);
    while (!configured) assert(wl_display_dispatch(other) >= 0);
    attach_color(peer.shm, surface, 96, 96, 0xffc08465);
    while (!presented) assert(wl_display_dispatch(other) >= 0);

    Display *host = XOpenDisplay(NULL);
    assert(host);
    Window view = strtoul(getenv("NOVA_XID"), NULL, 10);
    expect_pixel_at(host, view, 116, 18, 0xc08465);
    assert(system("xdotool search --onlyvisible --name 'nova-linux' windowfocus mousemove --window %1 25 25 mousedown 1") == 0);
    while (!down) assert(wl_display_dispatch(display) >= 0);
    assert(last_press_serial);
    // The serial is live on the seat, but belongs to the first connection's click.
    xdg_toplevel_move(window, peer.seat, last_press_serial);
    assert(wl_display_roundtrip(other) >= 0);
    assert(system("xdotool mousemove_relative -- 40 20 mouseup 1") == 0);
    while (down) assert(wl_display_dispatch(display) >= 0);
    assert(local_x == 65 && local_y == 45);
    expect_pixel_at(host, view, 116, 18, 0xc08465);
    XCloseDisplay(host);
    xdg_toplevel_destroy(window);
    xdg_surface_destroy(xdg);
    wl_surface_destroy(surface);
    assert(wl_display_roundtrip(other) >= 0);
    wl_display_disconnect(other);
    puts("A live move serial from another Wayland client was rejected.");
}

static void check_input(struct wl_display *display, struct wl_surface *surface) {
    xdg_toplevel_move(test_top, seat, 0); // No pressed-button grab: must be ignored.
    assert(wl_display_roundtrip(display) >= 0);
    assert(system("xdotool search --onlyvisible --name 'nova-linux' windowfocus mousemove --window %1 25 25") == 0);
    while (local_x != 25 || local_y != 25) assert(wl_display_dispatch(display) >= 0);
    assert(system("xdotool mousedown 1") == 0);
    while (!down) assert(wl_display_dispatch(display) >= 0);
    assert(wl_display_roundtrip(display) >= 0); // The move request was processed.
    if (getenv("NOVA_CRASH_DURING_DRAG")) {
        Display *host = XOpenDisplay(NULL);
        assert(host);
        Window view = strtoul(getenv("NOVA_XID"), NULL, 10);
        assert(system("xdotool mousemove_relative -- 130 110") == 0);
        expect_pixel_at(host, view, 150, 130, 0x507d87);
        _exit(0); // Disconnect while the initiating button is still held.
    }
    assert(system("xdotool mousemove_relative -- 130 110 mouseup 1") == 0);
    while (down) assert(wl_display_dispatch(display) >= 0);
    assert(system("xdotool mousemove_relative -- 8 8") == 0);
    while (local_x != 33 || local_y != 33) assert(wl_display_dispatch(display) >= 0);
    assert(system("xdotool key a mousedown 3") == 0);
    while (!key_received || !down) assert(wl_display_dispatch(display) >= 0);
    assert(wl_display_roundtrip(display) >= 0);
    assert(system("xdotool mousemove_relative -- 48 32") == 0);
    while (width != 144 || height != 128) assert(wl_display_dispatch(display) >= 0);
    assert(wl_display_roundtrip(display) >= 0);
    attach(surface, width, height);
    while (!presented) assert(wl_display_dispatch(display) >= 0);
    assert(system("xdotool mouseup 3") == 0);
    while (down) assert(wl_display_dispatch(display) >= 0);
    assert(wl_display_roundtrip(display) >= 0);
    int x = local_x, y = local_y;
    xdg_toplevel_move(test_top, seat, last_press_serial); // Stale after release.
    assert(wl_display_roundtrip(display) >= 0);
    assert(system("xdotool mousemove_relative -- 4 4") == 0);
    while (local_x == x && local_y == y) assert(wl_display_dispatch(display) >= 0);
    assert(local_x == x + 4 && local_y == y + 4);
    // Check the host framebuffer as well as the Wayland protocol. After the
    // move and resize, (265,224) lies only inside the enlarged window.
    Display *host = XOpenDisplay(NULL);
    assert(host);
    Window view = strtoul(getenv("NOVA_XID"), NULL, 10);
    expect_pixel(host, view, 0x507d87);
    xdg_toplevel_set_minimized(test_top);
    assert(wl_display_roundtrip(display) >= 0);
    expect_pixel(host, view, 0x1f2124);
    assert(system("xdotool key Super_L+Shift_L+m") == 0);
    expect_pixel(host, view, 0x507d87);
    xdg_toplevel_set_minimized(test_top);
    assert(wl_display_roundtrip(display) >= 0);
    expect_pixel(host, view, 0x1f2124);
    char resize_view[96];
    snprintf(resize_view, sizeof resize_view, "xdotool windowsize --sync %lu 700 500", view);
    assert(system(resize_view) == 0);
    XWindowAttributes attributes;
    assert(XGetWindowAttributes(host, view, &attributes));
    assert(attributes.width == 700 && attributes.height == 500);
    expect_pixel_at(host, view, 33, attributes.height - 22, 0xa7cdfd);
    char click_shelf[128];
    snprintf(click_shelf, sizeof click_shelf, "xdotool mousemove --window %lu 34 %d sleep 0.05 click 1",
             view, attributes.height - 34);
    assert(system(click_shelf) == 0);
    expect_pixel(host, view, 0x507d87);
    snprintf(resize_view, sizeof resize_view, "xdotool windowsize --sync %lu 800 600", view);
    assert(system(resize_view) == 0);
    XCloseDisplay(host);
}
#endif
