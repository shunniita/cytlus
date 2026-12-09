#include <errno.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int32_t read_i8_3(int8_t i);
int32_t write_i8_3(int8_t i);
int32_t read_i16_3(int16_t i);
int32_t write_i16_3(int16_t i);
int32_t read_i32_3(int32_t i);
int32_t write_i32_3(int32_t i);
int32_t read_i64_3(int64_t i);
int32_t write_i64_3(int64_t i);
int32_t read_u8_3(uint8_t i);
int32_t write_u8_3(uint8_t i);
int32_t read_u16_3(uint16_t i);
int32_t write_u16_3(uint16_t i);
int32_t read_u32_3(uint32_t i);
int32_t write_u32_3(uint32_t i);
int32_t read_u64_3(uint64_t i);
int32_t write_u64_3(uint64_t i);
int32_t read_i8_300(int8_t i);
int32_t write_i8_300(int8_t i);
int32_t read_u8_300(uint8_t i);
int32_t write_u8_300(uint8_t i);
int32_t store_row(int64_t i);
int32_t nested_read_outer(int64_t i);
int32_t nested_read_inner(int64_t i);
int32_t nested_write_outer(int64_t i);
int32_t nested_write_inner(int64_t i);
int32_t read_point(int64_t i);
int32_t write_point(int64_t i);
int32_t read_box(int64_t i);
int32_t write_box(int64_t i);
int32_t read_returned_array(int64_t i);
int32_t read_returned_array_indexed(int64_t i);
int32_t read_returned_box(int64_t i);
int32_t for_init(int64_t i);
int32_t for_condition(int64_t i);
int32_t for_update(int64_t i);
int32_t for_body(int64_t i);
int32_t ordered_scalar_store(int64_t i);
int32_t ordered_array_store(int64_t i);
int32_t literal_root(int64_t i);
int32_t short_circuit_branch(int64_t i);

/* Normalize platform-dependent abort status to a marker and exit code; C11 7.14.1.1p5 permits library calls in handlers invoked by abort. */
static void on_abort(int signum) {
    (void)signum;
    printf("CYTLUS_ABORT\n");
    fflush(stdout);
    _Exit(43);
}

int main(int argc, char **argv) {
    signal(SIGABRT, on_abort);
    const struct { const char *name; int type; } functions[] = {
        { "read_i8_3", 0 },
        { "write_i8_3", 0 },
        { "read_i16_3", 1 },
        { "write_i16_3", 1 },
        { "read_i32_3", 2 },
        { "write_i32_3", 2 },
        { "read_i64_3", 3 },
        { "write_i64_3", 3 },
        { "read_u8_3", 4 },
        { "write_u8_3", 4 },
        { "read_u16_3", 5 },
        { "write_u16_3", 5 },
        { "read_u32_3", 6 },
        { "write_u32_3", 6 },
        { "read_u64_3", 7 },
        { "write_u64_3", 7 },
        { "read_i8_300", 0 },
        { "write_i8_300", 0 },
        { "read_u8_300", 4 },
        { "write_u8_300", 4 },
        { "store_row", 3 },
        { "nested_read_outer", 3 },
        { "nested_read_inner", 3 },
        { "nested_write_outer", 3 },
        { "nested_write_inner", 3 },
        { "read_point", 3 },
        { "write_point", 3 },
        { "read_box", 3 },
        { "write_box", 3 },
        { "read_returned_array", 3 },
        { "read_returned_array_indexed", 3 },
        { "read_returned_box", 3 },
        { "for_init", 3 },
        { "for_condition", 3 },
        { "for_update", 3 },
        { "for_body", 3 },
        { "ordered_scalar_store", 3 },
        { "ordered_array_store", 3 },
        { "literal_root", 3 },
        { "short_circuit_branch", 3 },
    };
    const size_t count = sizeof(functions) / sizeof(functions[0]);
    const long long minimum[] = { INT8_MIN, INT16_MIN, INT32_MIN, INT64_MIN };
    const long long maximum[] = { INT8_MAX, INT16_MAX, INT32_MAX, INT64_MAX };
    const unsigned long long unsigned_maximum[] = { UINT8_MAX, UINT16_MAX, UINT32_MAX, UINT64_MAX };
    size_t selected;
    int type;
    const char *digits;
    char *end;
    long long signed_value = 0;
    unsigned long long unsigned_value = 0;
    int32_t r;
    if (argc != 3) {
        fprintf(stderr, "usage: %s function decimal-index\n", argv[0]);
        return 2;
    }
    for (selected = 0; selected < count; selected++) {
        if (strcmp(argv[1], functions[selected].name) == 0) { break; }
    }
    if (selected == count) {
        fprintf(stderr, "unknown function: %s\n", argv[1]);
        return 2;
    }
    type = functions[selected].type;
    digits = argv[2];
    if (type < 4 && *digits == '-') { digits++; }
    if (*digits == '\0') {
        fprintf(stderr, "empty decimal index: %s\n", argv[2]);
        return 2;
    }
    for (; *digits != '\0'; digits++) {
        if (*digits < '0' || *digits > '9') {
            fprintf(stderr, "invalid decimal index: %s\n", argv[2]);
            return 2;
        }
    }
    errno = 0;
    if (type < 4) {
        signed_value = strtoll(argv[2], &end, 10);
        if (errno != 0 || end == argv[2] || *end != '\0' || signed_value < minimum[type] || signed_value > maximum[type]) {
            fprintf(stderr, "signed index out of range: %s\n", argv[2]);
            return 2;
        }
    } else {
        unsigned_value = strtoull(argv[2], &end, 10);
        if (errno != 0 || end == argv[2] || *end != '\0' || argv[2][0] == '-' || unsigned_value > unsigned_maximum[type - 4]) {
            fprintf(stderr, "unsigned index out of range: %s\n", argv[2]);
            return 2;
        }
    }
    switch (selected) {
        case 0: r = read_i8_3((int8_t)signed_value); break;
        case 1: r = write_i8_3((int8_t)signed_value); break;
        case 2: r = read_i16_3((int16_t)signed_value); break;
        case 3: r = write_i16_3((int16_t)signed_value); break;
        case 4: r = read_i32_3((int32_t)signed_value); break;
        case 5: r = write_i32_3((int32_t)signed_value); break;
        case 6: r = read_i64_3((int64_t)signed_value); break;
        case 7: r = write_i64_3((int64_t)signed_value); break;
        case 8: r = read_u8_3((uint8_t)unsigned_value); break;
        case 9: r = write_u8_3((uint8_t)unsigned_value); break;
        case 10: r = read_u16_3((uint16_t)unsigned_value); break;
        case 11: r = write_u16_3((uint16_t)unsigned_value); break;
        case 12: r = read_u32_3((uint32_t)unsigned_value); break;
        case 13: r = write_u32_3((uint32_t)unsigned_value); break;
        case 14: r = read_u64_3((uint64_t)unsigned_value); break;
        case 15: r = write_u64_3((uint64_t)unsigned_value); break;
        case 16: r = read_i8_300((int8_t)signed_value); break;
        case 17: r = write_i8_300((int8_t)signed_value); break;
        case 18: r = read_u8_300((uint8_t)unsigned_value); break;
        case 19: r = write_u8_300((uint8_t)unsigned_value); break;
        case 20: r = store_row((int64_t)signed_value); break;
        case 21: r = nested_read_outer((int64_t)signed_value); break;
        case 22: r = nested_read_inner((int64_t)signed_value); break;
        case 23: r = nested_write_outer((int64_t)signed_value); break;
        case 24: r = nested_write_inner((int64_t)signed_value); break;
        case 25: r = read_point((int64_t)signed_value); break;
        case 26: r = write_point((int64_t)signed_value); break;
        case 27: r = read_box((int64_t)signed_value); break;
        case 28: r = write_box((int64_t)signed_value); break;
        case 29: r = read_returned_array((int64_t)signed_value); break;
        case 30: r = read_returned_array_indexed((int64_t)signed_value); break;
        case 31: r = read_returned_box((int64_t)signed_value); break;
        case 32: r = for_init((int64_t)signed_value); break;
        case 33: r = for_condition((int64_t)signed_value); break;
        case 34: r = for_update((int64_t)signed_value); break;
        case 35: r = for_body((int64_t)signed_value); break;
        case 36: r = ordered_scalar_store((int64_t)signed_value); break;
        case 37: r = ordered_array_store((int64_t)signed_value); break;
        case 38: r = literal_root((int64_t)signed_value); break;
        case 39: r = short_circuit_branch((int64_t)signed_value); break;
        default: return 2;
    }
    printf("%d\n", (int)r);
    fflush(stdout);
    return 0;
}
