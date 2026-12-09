#include <stdint.h>
#include <signal.h>
#include <stdlib.h>

static int32_t history;
static int32_t expected_trap_history;

int32_t tick(int32_t code, int32_t value) {
    history = history * 10 + code;
    return value;
}

int32_t trace(void) { return history; }
void reset(void) { history = 0; }

static void on_abort(int signal_number) {
    (void)signal_number;
    _Exit(history == expected_trap_history ? 43 : 44);
}

void install_trap(int32_t expected_history) {
    expected_trap_history = expected_history;
    signal(SIGABRT, on_abort);
}
