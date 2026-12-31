/* ---- RAM Android NativeActivity packaging glue ----
 * Appended only by `ram package` for Android APK builds. The RAM program still
 * starts at `main`; a worker thread runs it while NativeActivity callbacks
 * attach/detach the window and input queue on the activity thread. */

#include <android/native_activity.h>
#include <pthread.h>

int main(int argc, char** argv);

static ANativeActivity* ram_android_activity = 0;
static ANativeWindow* ram_android_activity_window = 0;
static pthread_t ram_android_activity_thread;
static int ram_android_activity_started = 0;

static void* ram_android_activity_main(void* arg) {
    (void)arg;
    main(0, 0);
    ANativeActivity* activity = __atomic_load_n(&ram_android_activity, __ATOMIC_ACQUIRE);
    if (activity) ANativeActivity_finish(activity);
    return 0;
}

static void ram_android_activity_start(void) {
    if (ram_android_activity_started) return;
    ram_android_activity_started = 1;
    pthread_attr_t attr;
    pthread_attr_init(&attr);
    pthread_attr_setstacksize(&attr, (size_t)8 * 1024 * 1024);
    if (pthread_create(&ram_android_activity_thread, &attr, ram_android_activity_main, 0) != 0) {
        ram_android_activity_started = 0;
    }
    pthread_attr_destroy(&attr);
}

static void ram_android_cb_start(ANativeActivity* activity) {
    (void)activity;
}

static void ram_android_cb_resume(ANativeActivity* activity) {
    (void)activity;
    ram_gui_android_request_resume();
}

static void ram_android_cb_pause(ANativeActivity* activity) {
    (void)activity;
    ram_gui_android_request_pause();
}

static void ram_android_cb_stop(ANativeActivity* activity) {
    (void)activity;
}

static void ram_android_cb_destroy(ANativeActivity* activity) {
    (void)activity;
    ram_gui_android_request_close();
    ram_gui_android_detach_window();
    ram_gui_android_detach_input_queue(0);
    ram_android_activity_window = 0;
    __atomic_store_n(&ram_android_activity, (ANativeActivity*)0, __ATOMIC_RELEASE);
}

static void ram_android_cb_focus(ANativeActivity* activity, int has_focus) {
    (void)activity;
    ram_gui_android_request_focus(has_focus);
}

static void ram_android_cb_window_created(ANativeActivity* activity, ANativeWindow* window) {
    __atomic_store_n(&ram_android_activity, activity, __ATOMIC_RELEASE);
    ram_android_activity_window = window;
    ram_gui_android_attach_window(window);
    ram_android_activity_start();
}

static void ram_android_cb_window_resized(ANativeActivity* activity, ANativeWindow* window) {
    (void)activity;
    if (window) {
        ram_android_activity_window = window;
        ram_gui_android_attach_window(window);
        ram_gui_android_request_resize(ANativeWindow_getWidth(window), ANativeWindow_getHeight(window));
    }
}

static void ram_android_cb_window_redraw(ANativeActivity* activity, ANativeWindow* window) {
    (void)activity;
    (void)window;
    ram_gui_android_request_redraw();
}

static void ram_android_cb_window_destroyed(ANativeActivity* activity, ANativeWindow* window) {
    (void)activity;
    (void)window;
    /* Losing the surface happens on pause/config changes too; keep the RAM
     * loop alive and let the next window-created callback attach a fresh
     * surface. Activity destruction is the only path that requests Close. */
    ram_gui_android_detach_window();
    ram_android_activity_window = 0;
}

static void ram_android_cb_input_created(ANativeActivity* activity, AInputQueue* queue) {
    (void)activity;
    ram_gui_android_attach_input_queue(queue);
}

static void ram_android_cb_input_destroyed(ANativeActivity* activity, AInputQueue* queue) {
    (void)activity;
    ram_gui_android_detach_input_queue(queue);
}

void ANativeActivity_onCreate(ANativeActivity* activity, void* saved_state, size_t saved_state_size) {
    (void)saved_state;
    (void)saved_state_size;
    __atomic_store_n(&ram_android_activity, activity, __ATOMIC_RELEASE);
    activity->callbacks->onStart = ram_android_cb_start;
    activity->callbacks->onResume = ram_android_cb_resume;
    activity->callbacks->onPause = ram_android_cb_pause;
    activity->callbacks->onStop = ram_android_cb_stop;
    activity->callbacks->onDestroy = ram_android_cb_destroy;
    activity->callbacks->onWindowFocusChanged = ram_android_cb_focus;
    activity->callbacks->onNativeWindowCreated = ram_android_cb_window_created;
    activity->callbacks->onNativeWindowResized = ram_android_cb_window_resized;
    activity->callbacks->onNativeWindowRedrawNeeded = ram_android_cb_window_redraw;
    activity->callbacks->onNativeWindowDestroyed = ram_android_cb_window_destroyed;
    activity->callbacks->onInputQueueCreated = ram_android_cb_input_created;
    activity->callbacks->onInputQueueDestroyed = ram_android_cb_input_destroyed;
}
