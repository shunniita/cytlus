/* Only function-entry calls are inserted into generated C. Its runtime and
   expression text are retained verbatim, including the original abort trap.
   @: driver entered; other letters: fixed generated-entry map; C: returned.
   Marker meanings are local to each oracle case; no expression is rewritten. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void order_trace(char marker) {
    /* A marker must survive abort or a killed process, without buffered output. */
    if (fputc(marker, stderr) == EOF || fflush(stderr) != 0) abort();
}

/* CYTLUS_ORDER_MAIN */
int main(int argc, char **argv) {
    i32 result;
    if (argc != 2) return 2;
    if (strcmp(argv[1], "--list") == 0) {
        puts("success\n"
             "trap-first\n"
             "spin-first\n"
             "right-trap\n"
             "comparisons\n"
             "floats\n"
             "arguments\n"
             "slots\n"
             "binary-trap\n"
             "two-traps\n"
             "call-trap\n"
             "call-spin\n"
             "aggregate-reverse\n"
             "aggregate-nested\n"
             "aggregate-arguments\n"
             "aggregate-copy\n"
             "aggregate-return\n"
             "aggregate-scalar\n"
             "aggregate-projection\n"
             "struct-trap\n"
             "array-trap\n"
             "read-binding\n"
             "read-mixed\n"
             "read-call\n"
             "read-literal\n"
             "read-nested\n"
             "read-trap\n"
             "read-call-trap\n"
             "place-scalar\n"
             "place-grid\n"
             "place-mixed\n"
             "place-struct\n"
             "place-struct-swap\n"
             "place-array-swap\n"
             "place-nested\n"
             "place-trap\n"
             "place-outer-trap\n"
             "place-rhs-trap\n"
             "dynamic-false\n"
             "dynamic-true\n"
             "toggle-false\n"
             "toggle-true\n"
             "finite\n"
             "nested-loops\n"
             "short-and\n"
             "short-or\n"
             "short-nested\n"
             "short-traps\n"
             "branch-if\n"
             "branch-else-if\n"
             "branch-else\n"
             "recursive\n"
             "loop-trap\n"
             "loop-spin\n"
             "loop-short\n"
             "for-sequence\n"
             "for-false\n"
             "for-return\n"
             "for-update-trap\n"
             "for-condition-trap\n"
             "for-condition-spin\n"
             "string-compare\n"
             "string-index\n"
             "string-index-trap\n"
             "string-root-spin\n"
             "string-compare-trap\n"
             "string-field-index\n"
             "string-length\n"
             "string-index-stop");
        return 0;
    }
    order_trace('@');
    if (strcmp(argv[1], "success") == 0) result = order_success();
    else if (strcmp(argv[1], "trap-first") == 0) result = order_trap_first();
    else if (strcmp(argv[1], "spin-first") == 0) result = order_spin_first();
    else if (strcmp(argv[1], "right-trap") == 0) result = order_right_trap();
    else if (strcmp(argv[1], "comparisons") == 0) result = eo_comparisons();
    else if (strcmp(argv[1], "floats") == 0) result = eo_floats();
    else if (strcmp(argv[1], "slots") == 0) result = order_slots();
    else if (strcmp(argv[1], "arguments") == 0) result = eo_arguments();
    else if (strcmp(argv[1], "binary-trap") == 0) result = order_binary_trap();
    else if (strcmp(argv[1], "two-traps") == 0) result = order_two_traps();
    else if (strcmp(argv[1], "call-trap") == 0) result = order_call_trap();
    else if (strcmp(argv[1], "call-spin") == 0) result = order_call_spin();
    else if (strcmp(argv[1], "aggregate-reverse") == 0) result = ag_reverse();
    else if (strcmp(argv[1], "aggregate-nested") == 0) result = ag_nested();
    else if (strcmp(argv[1], "aggregate-arguments") == 0) result = ag_arguments();
    else if (strcmp(argv[1], "aggregate-copy") == 0) result = ag_copy();
    else if (strcmp(argv[1], "aggregate-return") == 0) result = ag_return().a;
    else if (strcmp(argv[1], "aggregate-scalar") == 0) result = ag_scalar_projection();
    else if (strcmp(argv[1], "aggregate-projection") == 0) result = ag_array_projection();
    else if (strcmp(argv[1], "struct-trap") == 0) result = ag_trap_struct();
    else if (strcmp(argv[1], "array-trap") == 0) result = ag_trap_array();
    else if (strcmp(argv[1], "read-binding") == 0) result = rd_binding();
    else if (strcmp(argv[1], "read-mixed") == 0) result = rd_mixed();
    else if (strcmp(argv[1], "read-call") == 0) result = rd_call();
    else if (strcmp(argv[1], "read-literal") == 0) result = rd_literal();
    else if (strcmp(argv[1], "read-nested") == 0) result = rd_nested();
    else if (strcmp(argv[1], "read-trap") == 0) result = rd_trap();
    else if (strcmp(argv[1], "read-call-trap") == 0) result = rd_call_trap();
    else if (strcmp(argv[1], "place-scalar") == 0) result = pl_scalar();
    else if (strcmp(argv[1], "place-grid") == 0) result = pl_grid();
    else if (strcmp(argv[1], "place-mixed") == 0) result = pl_mixed();
    else if (strcmp(argv[1], "place-struct") == 0) result = pl_struct();
    else if (strcmp(argv[1], "place-struct-swap") == 0) result = pl_struct_swap();
    else if (strcmp(argv[1], "place-array-swap") == 0) result = pl_array_swap();
    else if (strcmp(argv[1], "place-nested") == 0) result = pl_nested();
    else if (strcmp(argv[1], "place-trap") == 0) result = pl_trap();
    else if (strcmp(argv[1], "place-outer-trap") == 0) result = pl_outer_trap();
    else if (strcmp(argv[1], "place-rhs-trap") == 0) result = pl_rhs_trap();
    else if (strcmp(argv[1], "dynamic-false") == 0) result = cf_dynamic(false);
    else if (strcmp(argv[1], "dynamic-true") == 0) result = cf_dynamic(true);
    else if (strcmp(argv[1], "toggle-false") == 0) result = cf_toggle(false);
    else if (strcmp(argv[1], "toggle-true") == 0) result = cf_toggle(true);
    else if (strcmp(argv[1], "finite") == 0) result = cf_finite();
    else if (strcmp(argv[1], "nested-loops") == 0) result = cf_nested_loops();
    else if (strcmp(argv[1], "short-and") == 0) result = cf_short_and();
    else if (strcmp(argv[1], "short-or") == 0) result = cf_short_or();
    else if (strcmp(argv[1], "short-nested") == 0) result = cf_short_nested();
    else if (strcmp(argv[1], "short-traps") == 0) result = cf_short_traps();
    else if (strcmp(argv[1], "branch-if") == 0) result = cf_branch(1);
    else if (strcmp(argv[1], "branch-else-if") == 0) result = cf_branch(0);
    else if (strcmp(argv[1], "branch-else") == 0) result = cf_else();
    else if (strcmp(argv[1], "recursive") == 0) result = cf_recursive(2);
    else if (strcmp(argv[1], "loop-trap") == 0) result = cf_loop_trap();
    else if (strcmp(argv[1], "loop-spin") == 0) result = cf_loop_spin();
    else if (strcmp(argv[1], "loop-short") == 0) result = cf_loop_short();
    else if (strcmp(argv[1], "for-sequence") == 0) result = cf_for_sequence();
    else if (strcmp(argv[1], "for-false") == 0) result = cf_for_false();
    else if (strcmp(argv[1], "for-return") == 0) result = cf_for_return();
    else if (strcmp(argv[1], "for-update-trap") == 0) result = cf_for_update_trap();
    else if (strcmp(argv[1], "for-condition-trap") == 0) result = cf_for_condition_trap();
    else if (strcmp(argv[1], "for-condition-spin") == 0) result = cf_for_condition_spin();
    else if (strcmp(argv[1], "string-compare") == 0) result = st_compare();
    else if (strcmp(argv[1], "string-index") == 0) result = st_index();
    else if (strcmp(argv[1], "string-index-trap") == 0) result = st_index_trap();
    else if (strcmp(argv[1], "string-root-spin") == 0) result = st_root_spin();
    else if (strcmp(argv[1], "string-compare-trap") == 0) result = st_compare_trap();
    else if (strcmp(argv[1], "string-field-index") == 0) result = st_field_index();
    else if (strcmp(argv[1], "string-length") == 0) result = st_length();
    else if (strcmp(argv[1], "string-index-stop") == 0) result = st_index_stop();
    else return 2;
    order_trace('C');
    printf("%ld\n", (long)result);
    return 0;
}
