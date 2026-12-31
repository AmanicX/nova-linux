// Independent libwayland client: configure -> shm buffer -> frame callback.
#define _GNU_SOURCE
#include "xdg-shell-client.h"
#include <assert.h>
#include <string.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <unistd.h>

static struct wl_compositor *compositor;
static struct wl_shm *shm;
static struct xdg_wm_base *shell;
static struct wl_output *output;
static struct wl_seat *seat;
static int configured, presented, entered;
static uint32_t capabilities;

#ifdef NOVA_QMP_TEST
static int output_width, output_height;
static void output_geometry(void *data, struct wl_output *o, int32_t x, int32_t y,
                            int32_t w, int32_t h, int32_t subpixel, const char *make,
                            const char *model, int32_t transform) {}
static void output_mode(void *data, struct wl_output *o, uint32_t flags, int32_t w,
                        int32_t h, int32_t refresh) {
    if (flags & WL_OUTPUT_MODE_CURRENT) {
        output_width = w;
        output_height = h;
    }
}
static const struct wl_output_listener output_events = {
    .geometry = output_geometry, .mode = output_mode,
};
#endif

static void caps(void *data, struct wl_seat *s, uint32_t flags) { capabilities = flags; }
static const struct wl_seat_listener seat_events = {.capabilities = caps};
static void enter(void *data, struct wl_surface *s, struct wl_output *o) { entered = (o == output); }
static void leave(void *data, struct wl_surface *s, struct wl_output *o) { if (o == output) entered = 0; }
static const struct wl_surface_listener surface_events = {.enter = enter, .leave = leave};

static void global(void *data, struct wl_registry *registry, uint32_t id,
                   const char *name, uint32_t version) {
    if (!strcmp(name, "wl_compositor"))
        compositor = wl_registry_bind(registry, id, &wl_compositor_interface, 1);
    if (!strcmp(name, "wl_shm"))
        shm = wl_registry_bind(registry, id, &wl_shm_interface, 1);
    if (!strcmp(name, "xdg_wm_base"))
        shell = wl_registry_bind(registry, id, &xdg_wm_base_interface, 1);
    if (!strcmp(name, "wl_output")) {
        output = wl_registry_bind(registry, id, &wl_output_interface, 1);
#ifdef NOVA_QMP_TEST
        wl_output_add_listener(output, &output_events, NULL);
#endif
    }
    if (!strcmp(name, "wl_seat")) {
        seat = wl_registry_bind(registry, id, &wl_seat_interface, 1);
        wl_seat_add_listener(seat, &seat_events, NULL);
    }
}
static void removed(void *data, struct wl_registry *registry, uint32_t id) {}
static void configure(void *data, struct xdg_surface *surface, uint32_t serial) {
    xdg_surface_ack_configure(surface, serial);
    configured = 1;
}
static void frame(void *data, struct wl_callback *callback, uint32_t time) {
    wl_callback_destroy(callback);
    presented = 1;
}
static const struct wl_registry_listener globals = {global, removed};
static const struct xdg_surface_listener config = {configure};
static const struct wl_callback_listener done = {frame};

static void attach_color(struct wl_shm *buffers, struct wl_surface *surface,
                         int width, int height, uint32_t color) {
    int stride = width * 4, bytes = stride * height;
    int fd = memfd_create("nova-test-buffer", MFD_CLOEXEC);
    assert(fd >= 0 && ftruncate(fd, bytes) == 0);
    uint32_t *pixels = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    assert(pixels != MAP_FAILED);
    for (int i = 0; i < width * height; ++i) pixels[i] = color;
    struct wl_shm_pool *pool = wl_shm_create_pool(buffers, fd, bytes);
    struct wl_buffer *buffer = wl_shm_pool_create_buffer(pool, 0, width, height, stride, WL_SHM_FORMAT_XRGB8888);
    wl_surface_attach(surface, buffer, 0, 0);
    wl_surface_damage(surface, 0, 0, width, height);
    presented = 0;
    wl_callback_add_listener(wl_surface_frame(surface), &done, NULL);
    wl_surface_commit(surface);
    wl_buffer_destroy(buffer);
    wl_shm_pool_destroy(pool);
    munmap(pixels, bytes);
    close(fd);
}

static void attach(struct wl_surface *surface, int width, int height) {
    attach_color(shm, surface, width, height, 0xff507d87);
}

#if defined(NOVA_INPUT_TEST) || defined(NOVA_QMP_TEST)
#include "input-check.h"
#endif

int main(void) {
    struct wl_display *display = wl_display_connect(NULL);
    assert(display);
    struct wl_registry *registry = wl_display_get_registry(display);
    wl_registry_add_listener(registry, &globals, NULL);
    assert(wl_display_roundtrip(display) >= 0 && compositor && shm && shell);
    assert(wl_display_roundtrip(display) >= 0 && output && seat);
    assert((capabilities & WL_SEAT_CAPABILITY_POINTER) && (capabilities & WL_SEAT_CAPABILITY_KEYBOARD));
    struct wl_surface *surface = wl_compositor_create_surface(compositor);
    wl_surface_add_listener(surface, &surface_events, NULL);
    struct xdg_surface *xdg = xdg_wm_base_get_xdg_surface(shell, surface);
    xdg_surface_add_listener(xdg, &config, NULL);
    struct xdg_toplevel *window = xdg_surface_get_toplevel(xdg);
#if defined(NOVA_INPUT_TEST) || defined(NOVA_QMP_TEST)
    bind_input(window);
#endif
    assert(wl_display_roundtrip(display) >= 0 && !configured);
    wl_surface_commit(surface);
    while (!configured) assert(wl_display_dispatch(display) >= 0);

    attach(surface, 96, 96);
    while (!presented) assert(wl_display_dispatch(display) >= 0);
    assert(entered);
    if (getenv("NOVA_CRASH_AFTER_PRESENT")) _exit(0); // Abrupt disconnect fixture.
#if defined(NOVA_INPUT_TEST) || defined(NOVA_QMP_TEST)
#ifdef NOVA_INPUT_TEST
    if (getenv("NOVA_CHECK_MOVE_ISOLATION"))
        check_move_isolation(display);
    else
#endif
        check_input(display, surface);
#else
    // Reuse the same xdg_toplevel after a null-buffer unmap.
    configured = 0;
    wl_surface_attach(surface, NULL, 0, 0);
    wl_surface_commit(surface);
    assert(wl_display_roundtrip(display) >= 0);
    if (!configured) {
        wl_surface_commit(surface);
        while (!configured) assert(wl_display_dispatch(display) >= 0);
    }
    entered = 0;
    attach(surface, 112, 80);
    while (!presented) assert(wl_display_dispatch(display) >= 0);
    assert(entered);
    // Leave a mapped surface on screen for the opening trajectory to settle.
    if (getenv("NOVA_CHECK_OPENING")) usleep(300000);
#endif
    xdg_toplevel_destroy(window);
    xdg_surface_destroy(xdg);
    wl_surface_destroy(surface);
    assert(wl_display_roundtrip(display) >= 0);
    wl_display_disconnect(display);
}
