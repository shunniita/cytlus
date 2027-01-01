#include <string.h>

void note(int64_t value);
int32_t baselines(const NodeState *states, size_t n);
void lift(NodeState *states, size_t n);
int run_case(const char *name);

int32_t baselines(const NodeState *states, size_t n) {
    int32_t sum = 0;
    size_t i;
    note((int64_t)n);
    for (i = 0; i < n; i++) { sum += states[i].baseline; }
    return sum;
}

void lift(NodeState *states, size_t n) {
    size_t i;
    note((int64_t)n);
    for (i = 0; i < n; i++) { states[i].baseline += (int32_t)i + 1; }
}

int run_case(const char *name) {
    static NodeState states[3];
    if (strcmp(name, "normal") == 0) {
        note(track(states, 3, 1, 254));
        note(track(states, 3, 1, 255));
        states[1].baseline = 70;
        note(track(states, 3, 1, 2));
        note(states[1].last_seq);
        note(states[1].baseline);
        note(states[0].seen);
        note(track(states, 3, 3, 1));
        note(track(0, 0, 0, 1));
        note(lend());
        return 0;
    }
    if (strcmp(name, "bounds") == 0) {
        note(9);
        note(track(0, 1, 0, 1));
        return 93;
    }
    return 97;
}
