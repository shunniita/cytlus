#include <errno.h>
#include <inttypes.h>
#include <signal.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

bool shift_shl_i8(int8_t a, int8_t b);
bool shift_shl_i16(int16_t a, int16_t b);
bool shift_shl_i32(int32_t a, int32_t b);
bool shift_shl_i64(int64_t a, int64_t b);
bool shift_shl_u8(uint8_t a, uint8_t b);
bool shift_shl_u16(uint16_t a, uint16_t b);
bool shift_shl_u32(uint32_t a, uint32_t b);
bool shift_shl_u64(uint64_t a, uint64_t b);
bool shift_shr_i8(int8_t a, int8_t b);
bool shift_shr_i16(int16_t a, int16_t b);
bool shift_shr_i32(int32_t a, int32_t b);
bool shift_shr_i64(int64_t a, int64_t b);
bool shift_shr_u8(uint8_t a, uint8_t b);
bool shift_shr_u16(uint16_t a, uint16_t b);
bool shift_shr_u32(uint32_t a, uint32_t b);
bool shift_shr_u64(uint64_t a, uint64_t b);

int32_t shift_invalid_literal(void);
int32_t shift_invalid_constant(void);
int32_t shift_discard(bool right, int32_t amount);
int32_t shift_trap(bool right, bool first, int32_t n);
int32_t shift_option(bool right, bool first, int32_t n);
int32_t shift_result(bool right, bool first, int32_t n);
int32_t shift_coexist(int32_t amount);

static int64_t signed_value;
static uint64_t unsigned_value;
static unsigned observations;

bool shift_observe_signed(int64_t value) {
    signed_value = value;
    ++observations;
    return true;
}

bool shift_observe_unsigned(uint64_t value) {
    unsigned_value = value;
    ++observations;
    return true;
}

void shift_mark(int32_t marker) {
    printf("%" PRId32 "\n", marker);
    fflush(stdout);
}

void shift_note_none(void) {
    puts("none");
    fflush(stdout);
}

static void finish_trap(int status) {
    puts("trap");
    fflush(stdout);
    _Exit(status);
}

void cytlus_trap_handler(void) { finish_trap(42); }

static void on_abort(int signal_number) {
    (void)signal_number;
    finish_trap(43);
}

static void invalid_argument(const char *text) {
    fprintf(stderr, "invalid matrix argument: %s\n", text);
    exit(2);
}

static intmax_t parse_signed(const char *text, intmax_t low, intmax_t high) {
    char *end;
    errno = 0;
    intmax_t value = strtoimax(text, &end, 10);
    if (errno || end == text || *end || value < low || value > high) {
        invalid_argument(text);
    }
    return value;
}

static uintmax_t parse_unsigned(const char *text, uintmax_t low, uintmax_t high) {
    char *end;
    errno = 0;
    uintmax_t value = strtoumax(text, &end, 10);
    if (errno || end == text || *end || strchr(text, '-') || value < low || value > high) {
        invalid_argument(text);
    }
    return value;
}

static int print_value(bool some, bool is_signed) {
    if (observations != (some ? 1u : 0u)) {
        fprintf(stderr, "%s with %u value observations\n", some ? "some" : "none", observations);
        return 1;
    }
    puts(some ? "some" : "none");
    if (some) {
        if (is_signed) {
            printf("%" PRId64 "\n", signed_value);
        } else {
            printf("%" PRIu64 "\n", unsigned_value);
        }
    }
    return 0;
}

static int print_signed(bool some) { return print_value(some, true); }
static int print_unsigned(bool some) { return print_value(some, false); }

static int run_fixed_value(const char *operation, const char *a_text, const char *b_text) {
#define RUN_SHIFT(name, type, sign, low, high) \
    if (strcmp(operation, "shl_" #name) == 0 || strcmp(operation, "shr_" #name) == 0) { \
        type a = (type)parse_##sign(a_text, low, high); \
        type b = (type)parse_##sign(b_text, low, high); \
        bool some = operation[2] == 'l' ? shift_shl_##name(a, b) : shift_shr_##name(a, b); \
        return print_##sign(some); \
    }
    RUN_SHIFT(i8, int8_t, signed, INT8_MIN, INT8_MAX);
    RUN_SHIFT(i16, int16_t, signed, INT16_MIN, INT16_MAX);
    RUN_SHIFT(i32, int32_t, signed, INT32_MIN, INT32_MAX);
    RUN_SHIFT(i64, int64_t, signed, INT64_MIN, INT64_MAX);
    RUN_SHIFT(u8, uint8_t, unsigned, 0, UINT8_MAX);
    RUN_SHIFT(u16, uint16_t, unsigned, 0, UINT16_MAX);
    RUN_SHIFT(u32, uint32_t, unsigned, 0, UINT32_MAX);
    RUN_SHIFT(u64, uint64_t, unsigned, 0, UINT64_MAX);
#undef RUN_SHIFT
    invalid_argument(operation);
    return 2;
}

static bool shift8(bool is_signed, bool right, int32_t a, int32_t b) {
    if (is_signed) {
        return right ? shift_shr_i8((int8_t)a, (int8_t)b) : shift_shl_i8((int8_t)a, (int8_t)b);
    }
    return right ? shift_shr_u8((uint8_t)a, (uint8_t)b) : shift_shl_u8((uint8_t)a, (uint8_t)b);
}

static int32_t expected8(bool is_signed, bool right, int32_t a, int32_t b) {
    static const int32_t powers[] = {1, 2, 4, 8, 16, 32, 64, 128};
    int32_t scale = powers[b];
    if (right) {
        return a / scale - (a % scale < 0);
    }
    int32_t value = (a * scale) % 256;
    if (value < 0) { value += 256; }
    if (is_signed && value > INT8_MAX) { value -= 256; }
    return value;
}

static bool check8(bool is_signed, bool right, int32_t a, int32_t b) {
    bool fits = b >= 0 && b < 8;
    int32_t want = fits ? expected8(is_signed, right, a, b) : 0;
    observations = 0;
    signed_value = 0;
    unsigned_value = 0;
    bool some = shift8(is_signed, right, a, b);
    int32_t actual = is_signed ? (int32_t)signed_value : (int32_t)unsigned_value;
    if (some != fits || observations != (fits ? 1u : 0u) || (fits && actual != want)) {
        fprintf(stderr, "%s_%s(%" PRId32 ", %" PRId32 "): expected %s (%" PRId32
                "), got %s (%" PRId32 ", %u value observations)\n",
                right ? "shr" : "shl", is_signed ? "i8" : "u8", a, b, fits ? "some" : "none", want,
                some ? "some" : "none", actual, observations);
        return false;
    }
    return true;
}

static bool exhaust8(bool is_signed) {
    int32_t low = is_signed ? INT8_MIN : 0;
    int32_t high = is_signed ? INT8_MAX : UINT8_MAX;
    uint32_t count = 0;
    for (int32_t a = low; a <= high; ++a) {
        for (int32_t b = low; b <= high; ++b) {
            if (!check8(is_signed, false, a, b) || !check8(is_signed, true, a, b)) {
                return false;
            }
            count += 2;
        }
    }
    printf("%s: %" PRIu32 "\n", is_signed ? "i8" : "u8", count);
    return true;
}

static int finish_case(int32_t status, const char *success) {
    if (status != 0) {
        fprintf(stderr, "matrix case returned %" PRId32 "\n", status);
        return 1;
    }
    puts(success);
    return 0;
}

typedef int32_t (*interrupt_case)(bool right, bool first, int32_t n);

static int run_trace(const char *mode, const char *direction, const char *value) {
    const struct {
        const char *name;
        interrupt_case run;
        bool first;
        const char *success;
    } cases[] = {
        {"trap-first", shift_trap, true, "unexpected return"},
        {"trap-second", shift_trap, false, "unexpected return"},
        {"option-first", shift_option, true, "none"},
        {"option-second", shift_option, false, "none"},
        {"result-first", shift_result, true, "err"},
        {"result-second", shift_result, false, "err"}
    };
    bool right = strcmp(direction, "shr") == 0;
    if (!right && strcmp(direction, "shl") != 0) {
        invalid_argument(direction);
    }
    int32_t n = (int32_t)parse_signed(value, INT32_MIN, INT32_MAX);
    if (strcmp(mode, "discard") == 0) {
        return finish_case(shift_discard(right, n), "ok");
    }
    for (size_t i = 0; i < sizeof(cases) / sizeof(cases[0]); ++i) {
        if (strcmp(mode, cases[i].name) == 0) {
            return finish_case(cases[i].run(right, cases[i].first, n), cases[i].success);
        }
    }
    invalid_argument(mode);
    return 2;
}

int main(int argc, char **argv) {
    if (signal(SIGABRT, on_abort) == SIG_ERR) { return 3; }
    if (argc == 2 && strcmp(argv[1], "exhaustive") == 0) {
        return exhaust8(true) && exhaust8(false) ? 0 : 1;
    }
    if (argc == 2 && strcmp(argv[1], "invalid-literal") == 0) {
        return finish_case(shift_invalid_literal(), "none");
    }
    if (argc == 2 && strcmp(argv[1], "invalid-constant") == 0) {
        return finish_case(shift_invalid_constant(), "none");
    }
    if (argc == 3 && strcmp(argv[1], "coexist") == 0) {
        return finish_case(shift_coexist((int32_t)parse_signed(argv[2], 0, INT32_MAX)), "ok");
    }
    if (argc == 4 && (strcmp(argv[2], "shl") == 0 || strcmp(argv[2], "shr") == 0)) {
        return run_trace(argv[1], argv[2], argv[3]);
    }
    if (argc == 4) {
        return run_fixed_value(argv[1], argv[2], argv[3]);
    }
    return 2;
}
