static void cytlus_export_body_0(cytlus_slice_0 items) {
    Item *cytlus_temp0;

    const i64 n = cytlus_cast_i64_to_i64(items.cytlus_len);
    (void)n;
    cytlus_temp0 = &items.cytlus_data[cytlus_index_i64(0, items.cytlus_len)], (*cytlus_temp0).inner.b = 1;
    cytlus_temp0 = &items.cytlus_data[cytlus_index_i64(0, items.cytlus_len)], (*cytlus_temp0).tag = 2;
    cytlus_temp0 = &items.cytlus_data[cytlus_index_i64(0, items.cytlus_len)], (*cytlus_temp0).inner = (Inner){ .a = 3, .b = 4 };
    cytlus_temp0 = &items.cytlus_data[cytlus_index_i64(1, items.cytlus_len)], (*cytlus_temp0) = (Item){ .inner = (Inner){ .a = 5, .b = 6 }, .tag = 7 };
}

void write(Item *items, i64 n) {
    Item cytlus_empty = { 0 };
    const i64 cytlus_length = cytlus_cast_i64_to_i64(n);
    if (cytlus_length < 0 || (cytlus_length > 0 && items == 0)) { cytlus_trap(); }
    cytlus_export_body_0((cytlus_slice_0){ .cytlus_data = cytlus_length == 0 ? &cytlus_empty : items, .cytlus_len = cytlus_length });
}

static i32 cytlus_export_body_1(cytlus_slice_1 items) {
    const i64 n = cytlus_cast_i64_to_i64(items.cytlus_len);
    (void)n;
    return items.cytlus_data[cytlus_index_i64(0, items.cytlus_len)].inner.b;
}

i32 read_one(const Item *items, i64 n) {
    Item cytlus_empty_0 = { 0 };
    const i64 cytlus_length_0 = cytlus_cast_i64_to_i64(n);
    if (cytlus_length_0 < 0 || (cytlus_length_0 > 0 && items == 0)) { cytlus_trap(); }
    return cytlus_export_body_1((cytlus_slice_1){ .cytlus_data = cytlus_length_0 == 0 ? &cytlus_empty_0 : items, .cytlus_len = cytlus_length_0 });
}

static i64 cytlus_export_body_2(cytlus_slice_1 items) {
    const i64 n = cytlus_cast_i64_to_i64(items.cytlus_len);
    (void)n;
    return items.cytlus_len;
}

i64 unread(const Item *items, i64 n) {
    Item cytlus_empty_1 = { 0 };
    const i64 cytlus_length_1 = cytlus_cast_i64_to_i64(n);
    if (cytlus_length_1 < 0 || (cytlus_length_1 > 0 && items == 0)) { cytlus_trap(); }
    return cytlus_export_body_2((cytlus_slice_1){ .cytlus_data = cytlus_length_1 == 0 ? &cytlus_empty_1 : items, .cytlus_len = cytlus_length_1 });
}

static void cytlus_export_body_3(cytlus_slice_0 items) {
    Item *cytlus_temp1;

    const i64 n = cytlus_cast_i64_to_i64(items.cytlus_len);
    (void)n;
    fill((cytlus_temp1 = &items.cytlus_data[cytlus_index_i64(0, items.cytlus_len)], &(*cytlus_temp1)));
    cytlus_extern_fill_all(items);
}

void lend(Item *items, i64 n) {
    Item cytlus_empty_2 = { 0 };
    const i64 cytlus_length_2 = cytlus_cast_i64_to_i64(n);
    if (cytlus_length_2 < 0 || (cytlus_length_2 > 0 && items == 0)) { cytlus_trap(); }
    cytlus_export_body_3((cytlus_slice_0){ .cytlus_data = cytlus_length_2 == 0 ? &cytlus_empty_2 : items, .cytlus_len = cytlus_length_2 });
}
