/*
 * Direct-access reference for stack_slots.cyt.
 *
 * It keeps the same aggregate-return call sites, locals, checked arithmetic,
 * and observable results as Cytlus's generated C. It omits only the shared
 * call-result and array-literal slots whose cost task 5.5 measures.
 * The scalar argument capture remains on both sides of that comparison.
 */
#include <stdint.h>
#include <stdlib.h>

typedef int32_t i32;

static void cytlus_trap(void) { abort(); }

static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

typedef struct cytlus_array_i32_63 {
    i32 cytlus_items[63];
} cytlus_array_i32_63;

typedef struct cytlus_array_i32_64 {
    i32 cytlus_items[64];
} cytlus_array_i32_64;

typedef struct Payload {
    cytlus_array_i32_63 values;
    i32 marker;
} Payload;

Payload make_payload(i32 marker) {
    return (Payload){ .values = { { 0 } }, .marker = marker };
}

i32 add(i32 left, i32 right) {
    i32 cytlus_temp0;
    return cytlus_temp0 = left, cytlus_checked_add_i32(cytlus_temp0, right);
}

i32 call_result_slots(void) {
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    i32 argument_value;

    const i32 first = make_payload(1).marker;
    const i32 second = make_payload(2).marker;
    const i32 third = make_payload(3).marker;
    const i32 simultaneous = (argument_value = make_payload(4).marker,
        add(argument_value, make_payload(5).marker));
    return cytlus_temp1 = (cytlus_temp2 = (cytlus_temp3 = first,
        cytlus_checked_add_i32(cytlus_temp3, second)),
        cytlus_checked_add_i32(cytlus_temp2, third)),
        cytlus_checked_add_i32(cytlus_temp1, simultaneous);
}

i32 array_literal_slots(void) {
    i32 cytlus_temp6;
    i32 cytlus_temp7;

    cytlus_array_i32_64 values = { { 0 } };
    values.cytlus_items[0] = 1;
    const i32 first = values.cytlus_items[0];
    values.cytlus_items[0] = 2;
    const i32 second = values.cytlus_items[0];
    values.cytlus_items[0] = 3;
    return cytlus_temp6 = (cytlus_temp7 = first,
        cytlus_checked_add_i32(cytlus_temp7, second)),
        cytlus_checked_add_i32(cytlus_temp6, values.cytlus_items[0]);
}

i32 main(void) {
    i32 cytlus_temp9;
    return cytlus_temp9 = call_result_slots(),
        cytlus_checked_add_i32(cytlus_temp9, array_literal_slots());
}
