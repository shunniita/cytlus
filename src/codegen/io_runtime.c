/*
 * Fragments embedded into generated C. Each section between
 * "cytlus-io:begin <name>" and "cytlus-io:end <name>" is copied only when needed,
 * with its cytlus_io_<name> identifier replaced by the name CNames.io allocated.
 * The including file provides <stdio.h> and, on Windows for write_bytes,
 * <limits.h>, <io.h> and <fcntl.h>; <stdint.h> for write_signed,
 * write_unsigned and the format_* sections; <stdbool.h> for write_bool.
 * parse_float requires <stdint.h> and size_t; parse_f32 and parse_f64
 * require that common section first. Their guards are outside extracted sections.
 * encode_utf8 requires <stdint.h> and size_t. write_char requires encode_utf8 and
 * write_bytes. format_char requires encode_utf8, format_text and the sections
 * format_text needs. Neither writer validates the scalar value.
 * Parse return codes: 0 Ok, 1 Invalid, 2 OutOfRange; only Ok writes out.
 *
 * Return codes: 0 Ok, 1 InvalidUtf8, 2 Write, 3 Flush, 4 format length overflow.
 * Stream ids: 0 stdout, 1 stderr.
 * Newline ids: 0 Native (CRLF on Windows, LF elsewhere), 1 Lf, 2 CrLf.
 */

/* cytlus-io:begin write_bytes */
static int cytlus_io_write_bytes(int cytlus_io_stream, const unsigned char *cytlus_io_ptr, size_t cytlus_io_len) {
    FILE *cytlus_io_fp = cytlus_io_stream == 0 ? stdout : stderr;
#ifdef _WIN32
    if (fflush(cytlus_io_fp) != 0) {
        return 3;
    }
    if (cytlus_io_len == 0) {
        return 0;
    }
    int cytlus_io_original = _fileno(cytlus_io_fp);
    if (cytlus_io_original < 0) {
        return 2;
    }
    int cytlus_io_copy = _dup(cytlus_io_original);
    if (cytlus_io_copy < 0) {
        return 2;
    }

    int cytlus_io_status = 0;
    size_t cytlus_io_offset = 0;
    if (_setmode(cytlus_io_copy, _O_BINARY) == -1) {
        cytlus_io_status = 2;
    }
    while (cytlus_io_status == 0 && cytlus_io_offset < cytlus_io_len) {
        size_t cytlus_io_chunk = cytlus_io_len - cytlus_io_offset;
        if (cytlus_io_chunk > INT_MAX) {
            cytlus_io_chunk = INT_MAX;
        }
        int cytlus_io_n = _write(cytlus_io_copy, cytlus_io_ptr + cytlus_io_offset, (unsigned int)cytlus_io_chunk);
        if (cytlus_io_n <= 0) {
            cytlus_io_status = 2;
            break;
        }
        cytlus_io_offset += (size_t)cytlus_io_n;
    }
    if (_close(cytlus_io_copy) != 0 && cytlus_io_status == 0) {
        cytlus_io_status = 2;
    }
    return cytlus_io_status;
#else
    /* An empty range may come with a null pointer, so fwrite must not see it. */
    if (cytlus_io_len > 0) {
        if (fwrite(cytlus_io_ptr, 1, cytlus_io_len, cytlus_io_fp) != cytlus_io_len || ferror(cytlus_io_fp) != 0) {
            return 2;
        }
    }
    if (fflush(cytlus_io_fp) != 0) {
        return 3;
    }
    return 0;
#endif
}
/* cytlus-io:end write_bytes */

/* cytlus-io:begin flush */
static int cytlus_io_flush(int cytlus_io_stream) {
    if (fflush(cytlus_io_stream == 0 ? stdout : stderr) != 0) {
        return 3;
    }
    return 0;
}
/* cytlus-io:end flush */

/* cytlus-io:begin write_unsigned */
static int cytlus_io_write_unsigned(int cytlus_io_stream, uint64_t cytlus_io_value) {
    unsigned char cytlus_io_buf[20];
    size_t cytlus_io_start = sizeof cytlus_io_buf;
    do {
        cytlus_io_buf[--cytlus_io_start] = (unsigned char)('0' + cytlus_io_value % 10);
        cytlus_io_value /= 10;
    } while (cytlus_io_value != 0);
    return cytlus_io_write_bytes(cytlus_io_stream, cytlus_io_buf + cytlus_io_start, sizeof cytlus_io_buf - cytlus_io_start);
}
/* cytlus-io:end write_unsigned */

/* cytlus-io:begin write_signed */
static int cytlus_io_write_signed(int cytlus_io_stream, int64_t cytlus_io_value) {
    unsigned char cytlus_io_buf[21];
    size_t cytlus_io_start = sizeof cytlus_io_buf;
    /* Negating in uint64_t keeps INT64_MIN defined. */
    uint64_t cytlus_io_mag = cytlus_io_value < 0 ? (uint64_t)0 - (uint64_t)cytlus_io_value : (uint64_t)cytlus_io_value;
    do {
        cytlus_io_buf[--cytlus_io_start] = (unsigned char)('0' + cytlus_io_mag % 10);
        cytlus_io_mag /= 10;
    } while (cytlus_io_mag != 0);
    if (cytlus_io_value < 0) {
        cytlus_io_buf[--cytlus_io_start] = '-';
    }
    return cytlus_io_write_bytes(cytlus_io_stream, cytlus_io_buf + cytlus_io_start, sizeof cytlus_io_buf - cytlus_io_start);
}
/* cytlus-io:end write_signed */

/* cytlus-io:begin write_bool */
static int cytlus_io_write_bool(int cytlus_io_stream, bool cytlus_io_value) {
    return cytlus_io_value
        ? cytlus_io_write_bytes(cytlus_io_stream, (const unsigned char *)"true", 4)
        : cytlus_io_write_bytes(cytlus_io_stream, (const unsigned char *)"false", 5);
}
/* cytlus-io:end write_bool */

/* cytlus-io:begin write_newline */
static int cytlus_io_write_newline(int cytlus_io_stream, int cytlus_io_line) {
#ifdef _WIN32
    int cytlus_io_crlf = cytlus_io_line != 1;
#else
    int cytlus_io_crlf = cytlus_io_line == 2;
#endif
    return cytlus_io_crlf
        ? cytlus_io_write_bytes(cytlus_io_stream, (const unsigned char *)"\r\n", 2)
        : cytlus_io_write_bytes(cytlus_io_stream, (const unsigned char *)"\n", 1);
}
/* cytlus-io:end write_newline */

/* cytlus-io:begin validate_utf8 */
static inline int cytlus_io_validate_utf8(const unsigned char *cytlus_io_ptr, size_t cytlus_io_len) {
    while (cytlus_io_len != 0) {
        unsigned char cytlus_io_lead = *cytlus_io_ptr++;
        --cytlus_io_len;
        if (cytlus_io_lead <= 0x7f) {
            continue;
        }
        if (cytlus_io_lead < 0xc2 || cytlus_io_lead > 0xf4) {
            return 1;
        }
        size_t cytlus_io_tail = 1u + (cytlus_io_lead >= 0xe0) + (cytlus_io_lead >= 0xf0);
        if (cytlus_io_len < cytlus_io_tail) {
            return 1;
        }
        /* Exclude overlong encodings, surrogates and values above U+10FFFF. */
        unsigned char cytlus_io_second = *cytlus_io_ptr;
        if ((cytlus_io_lead == 0xe0 && cytlus_io_second < 0xa0) ||
            (cytlus_io_lead == 0xed && cytlus_io_second > 0x9f) ||
            (cytlus_io_lead == 0xf0 && cytlus_io_second < 0x90) ||
            (cytlus_io_lead == 0xf4 && cytlus_io_second > 0x8f)) {
            return 1;
        }
        for (size_t cytlus_io_i = 0; cytlus_io_i < cytlus_io_tail; ++cytlus_io_i) {
            if ((cytlus_io_ptr[cytlus_io_i] & 0xc0) != 0x80) {
                return 1;
            }
        }
        cytlus_io_ptr += cytlus_io_tail;
        cytlus_io_len -= cytlus_io_tail;
    }
    return 0;
}
/* cytlus-io:end validate_utf8 */

/* Whole-file legacy drivers do not request this otherwise unused fragment. */
#ifdef CYTLUS_IO_FLOAT_DIGITS
/* cytlus-io:begin float_digits */
typedef struct {
    uint32_t word[40];
    int used;
} cytlus_io_float_digits_big;

static void cytlus_io_float_digits_set(cytlus_io_float_digits_big *a, uint64_t value) {
    a->word[0] = (uint32_t)value;
    a->word[1] = (uint32_t)(value >> 32);
    a->used = a->word[1] != 0 ? 2 : 1;
}

static void cytlus_io_float_digits_shift(cytlus_io_float_digits_big *a, int shift) {
    int whole = shift / 32;
    int bits = shift % 32;
    uint64_t carry = 0;
    int i;
    for (i = 0; i < a->used; ++i) {
        uint64_t value = ((uint64_t)a->word[i] << bits) | carry;
        a->word[i] = (uint32_t)value;
        carry = value >> 32;
    }
    if (carry != 0) a->word[a->used++] = (uint32_t)carry;
    for (i = a->used - 1; i >= 0; --i) a->word[i + whole] = a->word[i];
    for (i = 0; i < whole; ++i) a->word[i] = 0;
    a->used += whole;
}

static void cytlus_io_float_digits_mul(cytlus_io_float_digits_big *a, uint32_t factor) {
    uint64_t carry = 0;
    int i;
    for (i = 0; i < a->used; ++i) {
        uint64_t value = (uint64_t)a->word[i] * factor + carry;
        a->word[i] = (uint32_t)value;
        carry = value >> 32;
    }
    if (carry != 0) a->word[a->used++] = (uint32_t)carry;
}

static void cytlus_io_float_digits_pow10(cytlus_io_float_digits_big *a, int power) {
    static const uint32_t powers[] = {
        1, 10, 100, 1000, 10000, 100000, 1000000, 10000000, 100000000, 1000000000
    };
    while (power >= 9) {
        cytlus_io_float_digits_mul(a, powers[9]);
        power -= 9;
    }
    cytlus_io_float_digits_mul(a, powers[power]);
}

static int cytlus_io_float_digits_cmp(const cytlus_io_float_digits_big *a, const cytlus_io_float_digits_big *b) {
    int i;
    if (a->used != b->used) return a->used < b->used ? -1 : 1;
    for (i = a->used - 1; i >= 0; --i) {
        if (a->word[i] != b->word[i]) return a->word[i] < b->word[i] ? -1 : 1;
    }
    return 0;
}

static void cytlus_io_float_digits_add(cytlus_io_float_digits_big *out, const cytlus_io_float_digits_big *a, const cytlus_io_float_digits_big *b) {
    uint64_t carry = 0;
    int i;
    out->used = a->used > b->used ? a->used : b->used;
    for (i = 0; i < out->used; ++i) {
        uint64_t value = carry;
        if (i < a->used) value += a->word[i];
        if (i < b->used) value += b->word[i];
        out->word[i] = (uint32_t)value;
        carry = value >> 32;
    }
    if (carry != 0) out->word[out->used++] = (uint32_t)carry;
}

static void cytlus_io_float_digits_sub(cytlus_io_float_digits_big *a, const cytlus_io_float_digits_big *b) {
    uint64_t borrow = 0;
    int i;
    for (i = 0; i < a->used; ++i) {
        uint64_t value = (uint64_t)a->word[i] - borrow;
        if (i < b->used) value -= b->word[i];
        a->word[i] = (uint32_t)value;
        borrow = value >> 63;
    }
    while (a->used > 1 && a->word[a->used - 1] == 0) --a->used;
}

static int cytlus_io_float_digits_generate(uint64_t f, int e, int narrow, unsigned char *digits, int *order) {
    cytlus_io_float_digits_big r, s, plus, minus, sum;
    uint64_t scan = f;
    int binary_order = e - 1;
    int k, estimate, count = 0;
    int inclusive = (f & 1) == 0;
    while (scan != 0) {
        ++binary_order;
        scan >>= 1;
    }
    /* floor(binary_order * log10(2)), including negative exponents. */
    estimate = binary_order * 78913;
    k = estimate >= 0 ? estimate / 262144 : -((-estimate + 262143) / 262144);
    ++k;
    cytlus_io_float_digits_set(&r, f);
    cytlus_io_float_digits_set(&s, 1);
    cytlus_io_float_digits_set(&plus, 1);
    cytlus_io_float_digits_set(&minus, 1);
    if (e >= 0) {
        cytlus_io_float_digits_shift(&r, e + 1 + narrow);
        cytlus_io_float_digits_shift(&s, 1 + narrow);
        cytlus_io_float_digits_shift(&plus, e + narrow);
        cytlus_io_float_digits_shift(&minus, e);
    } else {
        cytlus_io_float_digits_shift(&r, 1 + narrow);
        cytlus_io_float_digits_shift(&s, 1 - e + narrow);
        cytlus_io_float_digits_shift(&plus, narrow);
    }
    if (k >= 0) {
        cytlus_io_float_digits_pow10(&s, k);
    } else {
        cytlus_io_float_digits_pow10(&r, -k);
        cytlus_io_float_digits_pow10(&plus, -k);
        cytlus_io_float_digits_pow10(&minus, -k);
    }
    /* Normalize the upper endpoint into [s/10, s]; the estimate is within one. */
    cytlus_io_float_digits_add(&sum, &r, &plus);
    if (cytlus_io_float_digits_cmp(&sum, &s) > 0) {
        cytlus_io_float_digits_mul(&s, 10);
        ++k;
    } else {
        cytlus_io_float_digits_mul(&sum, 10);
        if (cytlus_io_float_digits_cmp(&sum, &s) < 0) {
            cytlus_io_float_digits_mul(&r, 10);
            cytlus_io_float_digits_mul(&plus, 10);
            cytlus_io_float_digits_mul(&minus, 10);
            --k;
        }
    }
    *order = k - 1;
    for (;;) {
        int digit = 0;
        int low, high, lower_cmp, upper_cmp, round_up;
        cytlus_io_float_digits_mul(&r, 10);
        cytlus_io_float_digits_mul(&plus, 10);
        cytlus_io_float_digits_mul(&minus, 10);
        while (cytlus_io_float_digits_cmp(&r, &s) >= 0) {
            cytlus_io_float_digits_sub(&r, &s);
            ++digit;
        }
        lower_cmp = cytlus_io_float_digits_cmp(&r, &minus);
        cytlus_io_float_digits_add(&sum, &r, &plus);
        upper_cmp = cytlus_io_float_digits_cmp(&sum, &s);
        low = lower_cmp < 0 || (inclusive && lower_cmp == 0);
        high = upper_cmp > 0 || (inclusive && upper_cmp == 0);
        digits[count++] = (unsigned char)('0' + digit);
        if (!low && !high) continue;
        sum = r;
        cytlus_io_float_digits_mul(&sum, 2);
        upper_cmp = cytlus_io_float_digits_cmp(&sum, &s);
        round_up = high && (!low || upper_cmp > 0 || (upper_cmp == 0 && (digit & 1)));
        if (round_up) {
            int i = count - 1;
            while (i >= 0 && digits[i] == '9') digits[i--] = '0';
            if (i < 0) {
                digits[0] = '1';
                count = 1;
                ++*order;
            } else {
                ++digits[i];
            }
        }
        while (count > 1 && digits[count - 1] == '0') --count;
        return count;
    }
}

static size_t cytlus_io_float_digits_format(unsigned char *buf, int sign, const unsigned char *digits, int count, int order) {
    size_t len = 0;
    int i;
    if (sign) buf[len++] = '-';
    if (order >= 0 && order <= 15) {
        for (i = 0; i <= order; ++i) buf[len++] = i < count ? digits[i] : '0';
        buf[len++] = '.';
        if (count <= order + 1) buf[len++] = '0';
        for (i = order + 1; i < count; ++i) buf[len++] = digits[i];
    } else if (order >= -5 && order < 0) {
        buf[len++] = '0';
        buf[len++] = '.';
        for (i = -1; i > order; --i) buf[len++] = '0';
        for (i = 0; i < count; ++i) buf[len++] = digits[i];
    } else {
        unsigned char exponent[3];
        int exponent_len = 0;
        buf[len++] = digits[0];
        if (count > 1) buf[len++] = '.';
        for (i = 1; i < count; ++i) buf[len++] = digits[i];
        buf[len++] = 'e';
        if (order < 0) {
            buf[len++] = '-';
            order = -order;
        }
        do {
            exponent[exponent_len++] = (unsigned char)('0' + order % 10);
            order /= 10;
        } while (order != 0);
        while (exponent_len > 0) buf[len++] = exponent[--exponent_len];
    }
    return len;
}

/* Nonzero finite inputs are supplied already decomposed by the caller. */
static int cytlus_io_float_digits(int cytlus_io_stream, int cytlus_io_sign, uint64_t cytlus_io_significand, int cytlus_io_exponent, int cytlus_io_lower_narrow) {
    unsigned char cytlus_io_digits[17];
    unsigned char cytlus_io_buf[32];
    int cytlus_io_order;
    int cytlus_io_count = cytlus_io_float_digits_generate(cytlus_io_significand, cytlus_io_exponent, cytlus_io_lower_narrow, cytlus_io_digits, &cytlus_io_order);
    size_t cytlus_io_len = cytlus_io_float_digits_format(cytlus_io_buf, cytlus_io_sign, cytlus_io_digits, cytlus_io_count, cytlus_io_order);
    return cytlus_io_write_bytes(cytlus_io_stream, cytlus_io_buf, cytlus_io_len);
}
/* cytlus-io:end float_digits */

/* cytlus-io:begin write_f32 */
static int cytlus_io_write_f32(int cytlus_io_stream, float cytlus_io_value) {
    union { float value; uint32_t bits; } cytlus_io_repr;
    uint32_t cytlus_io_fraction;
    int cytlus_io_sign, cytlus_io_exponent;
    cytlus_io_repr.value = cytlus_io_value;
    cytlus_io_sign = (int)(cytlus_io_repr.bits >> 31);
    cytlus_io_exponent = (int)((cytlus_io_repr.bits >> 23) & UINT32_C(255));
    cytlus_io_fraction = cytlus_io_repr.bits & UINT32_C(8388607);
    if (cytlus_io_exponent == 255) {
        if (cytlus_io_fraction != 0) return cytlus_io_write_bytes(cytlus_io_stream, (const unsigned char *)"NaN", 3);
        return cytlus_io_write_bytes(cytlus_io_stream, (const unsigned char *)(cytlus_io_sign ? "-inf" : "inf"), cytlus_io_sign ? 4 : 3);
    }
    if (cytlus_io_exponent == 0 && cytlus_io_fraction == 0) {
        return cytlus_io_write_bytes(cytlus_io_stream, (const unsigned char *)(cytlus_io_sign ? "-0.0" : "0.0"), cytlus_io_sign ? 4 : 3);
    }
    return cytlus_io_float_digits(cytlus_io_stream, cytlus_io_sign,
        cytlus_io_exponent == 0 ? cytlus_io_fraction : cytlus_io_fraction | UINT32_C(8388608),
        cytlus_io_exponent == 0 ? -149 : cytlus_io_exponent - 150,
        cytlus_io_fraction == 0 && cytlus_io_exponent > 1);
}
/* cytlus-io:end write_f32 */

/* cytlus-io:begin write_f64 */
static int cytlus_io_write_f64(int cytlus_io_stream, double cytlus_io_value) {
    union { double value; uint64_t bits; } cytlus_io_repr;
    uint64_t cytlus_io_fraction;
    int cytlus_io_sign, cytlus_io_exponent;
    cytlus_io_repr.value = cytlus_io_value;
    cytlus_io_sign = (int)(cytlus_io_repr.bits >> 63);
    cytlus_io_exponent = (int)((cytlus_io_repr.bits >> 52) & UINT64_C(2047));
    cytlus_io_fraction = cytlus_io_repr.bits & UINT64_C(4503599627370495);
    if (cytlus_io_exponent == 2047) {
        if (cytlus_io_fraction != 0) return cytlus_io_write_bytes(cytlus_io_stream, (const unsigned char *)"NaN", 3);
        return cytlus_io_write_bytes(cytlus_io_stream, (const unsigned char *)(cytlus_io_sign ? "-inf" : "inf"), cytlus_io_sign ? 4 : 3);
    }
    if (cytlus_io_exponent == 0 && cytlus_io_fraction == 0) {
        return cytlus_io_write_bytes(cytlus_io_stream, (const unsigned char *)(cytlus_io_sign ? "-0.0" : "0.0"), cytlus_io_sign ? 4 : 3);
    }
    return cytlus_io_float_digits(cytlus_io_stream, cytlus_io_sign,
        cytlus_io_exponent == 0 ? cytlus_io_fraction : cytlus_io_fraction | UINT64_C(4503599627370496),
        cytlus_io_exponent == 0 ? -1074 : cytlus_io_exponent - 1075,
        cytlus_io_fraction == 0 && cytlus_io_exponent > 1);
}
/* cytlus-io:end write_f64 */
#endif

#ifdef CYTLUS_IO_ENCODE_UTF8
/* cytlus-io:begin encode_utf8 */
static size_t cytlus_io_encode_utf8(uint32_t value, unsigned char out[4]) {
    if (value < 0x80) {
        out[0] = (unsigned char)value;
        return 1;
    }
    if (value < 0x800) {
        out[0] = (unsigned char)(0xc0 | (value >> 6));
        out[1] = (unsigned char)(0x80 | (value & 0x3f));
        return 2;
    }
    if (value < 0x10000) {
        out[0] = (unsigned char)(0xe0 | (value >> 12));
        out[1] = (unsigned char)(0x80 | ((value >> 6) & 0x3f));
        out[2] = (unsigned char)(0x80 | (value & 0x3f));
        return 3;
    }
    out[0] = (unsigned char)(0xf0 | ((value >> 18) & 0x07));
    out[1] = (unsigned char)(0x80 | ((value >> 12) & 0x3f));
    out[2] = (unsigned char)(0x80 | ((value >> 6) & 0x3f));
    out[3] = (unsigned char)(0x80 | (value & 0x3f));
    return 4;
}
/* cytlus-io:end encode_utf8 */
#endif

#ifdef CYTLUS_IO_WRITE_CHAR
/* cytlus-io:begin write_char */
static int cytlus_io_write_char(int cytlus_io_stream, uint32_t cytlus_io_value) {
    unsigned char cytlus_io_bytes[4];
    size_t cytlus_io_len = cytlus_io_encode_utf8(cytlus_io_value, cytlus_io_bytes);
    return cytlus_io_write_bytes(cytlus_io_stream, cytlus_io_bytes, cytlus_io_len);
}
/* cytlus-io:end write_char */
#endif

#ifdef CYTLUS_IO_FORMAT_CORE
/* cytlus-io:begin format_core */
typedef struct cytlus_io_fmt_sink {
    unsigned char *buf;
    size_t len;
    int (*drain)(struct cytlus_io_fmt_sink *);
    int stream;
    int status;
    size_t used;
    unsigned char chunk[512];
} cytlus_io_fmt_sink;
/* cytlus-io:end format_core */
#endif

#ifdef CYTLUS_IO_FORMAT_PUT
/* cytlus-io:begin format_put */
static void cytlus_io_fmt_put(cytlus_io_fmt_sink *sink, const unsigned char *bytes, size_t n) {
    if (n == 0 || sink->status != 0) return;
    if (sink->drain != NULL) {
        for (size_t i = 0; i < n; ++i) {
            sink->chunk[sink->used++] = bytes[i];
            if (sink->used == sizeof sink->chunk && sink->drain(sink) != 0) return;
        }
        return;
    }
    if (n > SIZE_MAX - sink->len) {
        sink->status = 4;
        return;
    }
    if (sink->buf != NULL) {
        for (size_t i = 0; i < n; ++i) sink->buf[sink->len + i] = bytes[i];
    }
    sink->len += n;
}
/* cytlus-io:end format_put */
#endif

#ifdef CYTLUS_IO_FORMAT_PAD
/* cytlus-io:begin format_pad */
static void cytlus_io_fmt_pad(cytlus_io_fmt_sink *sink, unsigned char byte, size_t n) {
    if (n == 0 || sink->status != 0) return;
    if (sink->drain != NULL) {
        for (size_t i = 0; i < n; ++i) {
            sink->chunk[sink->used++] = byte;
            if (sink->used == sizeof sink->chunk && sink->drain(sink) != 0) return;
        }
        return;
    }
    if (n > SIZE_MAX - sink->len) {
        sink->status = 4;
        return;
    }
    if (sink->buf != NULL) {
        for (size_t i = 0; i < n; ++i) sink->buf[sink->len + i] = byte;
    }
    sink->len += n;
}
/* cytlus-io:end format_pad */
#endif

#ifdef CYTLUS_IO_FORMAT_STREAM
/* cytlus-io:begin format_stream */
static int cytlus_io_fmt_drain(cytlus_io_fmt_sink *sink) {
    if (sink->status != 0) return sink->status;
    /* Even an empty final chunk must flush the stream. */
    sink->status = cytlus_io_write_bytes(sink->stream, sink->chunk, sink->used);
    sink->used = 0;
    return sink->status;
}
/* cytlus-io:end format_stream */
#endif

#ifdef CYTLUS_IO_FORMAT_INT
/* cytlus-io:begin format_int */
static void cytlus_io_fmt_int(cytlus_io_fmt_sink *sink, int64_t signed_value, uint64_t unsigned_value,
                              char conversion, unsigned flags, size_t width, int precision) {
    enum { left = 1, plus = 2, space = 4, alternate = 8, zero = 16 };
    unsigned base = conversion == 'o' ? 8 : (conversion == 'x' || conversion == 'X') ? 16 : 10;
    const char *alphabet = conversion == 'X' ? "0123456789ABCDEF" : "0123456789abcdef";
    unsigned char prefix[2];
    size_t prefix_len = 0;
    uint64_t value = unsigned_value;
    if (conversion == 'd' || conversion == 'i') {
        value = (uint64_t)signed_value;
        if (signed_value < 0) {
            /* Unsigned subtraction also covers INT64_MIN. */
            value = (uint64_t)0 - value;
            prefix[prefix_len++] = '-';
        } else if (flags & plus) {
            prefix[prefix_len++] = '+';
        } else if (flags & space) {
            prefix[prefix_len++] = ' ';
        }
    } else if (base == 16 && (flags & alternate) && value != 0) {
        prefix[prefix_len++] = '0';
        prefix[prefix_len++] = (unsigned char)conversion;
    }

    unsigned char digits[24];
    size_t start = sizeof digits;
    if (value != 0 || precision != 0) {
        do {
            digits[--start] = (unsigned char)alphabet[value % base];
            value /= base;
        } while (value != 0);
    }
    size_t count = sizeof digits - start;
    size_t zeros = precision > (int)count ? (size_t)precision - count : 0;
    if (base == 8 && (flags & alternate) && zeros == 0 && (count == 0 || digits[start] != '0')) {
        zeros = 1;
    }
    size_t length = prefix_len + zeros + count;
    size_t spaces = width > length ? width - length : 0;
    if ((flags & zero) && !(flags & left) && precision < 0) {
        zeros += spaces;
        spaces = 0;
    }
    if (!(flags & left)) cytlus_io_fmt_pad(sink, ' ', spaces);
    cytlus_io_fmt_put(sink, prefix, prefix_len);
    cytlus_io_fmt_pad(sink, '0', zeros);
    cytlus_io_fmt_put(sink, digits + start, count);
    if (flags & left) cytlus_io_fmt_pad(sink, ' ', spaces);
}
/* cytlus-io:end format_int */
#endif

#ifdef CYTLUS_IO_FORMAT_TEXT
/* cytlus-io:begin format_text */
static void cytlus_io_fmt_text(cytlus_io_fmt_sink *sink, const unsigned char *s, size_t len,
                               unsigned flags, size_t width, int precision) {
    enum { left = 1 };
    size_t cut = len;
    if (precision >= 0 && (size_t)precision < len) {
        cut = (size_t)precision;
        while (cut > 0 && (s[cut] & 0xc0) == 0x80) --cut;
    }
    size_t spaces = width > cut ? width - cut : 0;
    if (!(flags & left)) cytlus_io_fmt_pad(sink, ' ', spaces);
    cytlus_io_fmt_put(sink, s, cut);
    if (flags & left) cytlus_io_fmt_pad(sink, ' ', spaces);
}
/* cytlus-io:end format_text */
#endif

#ifdef CYTLUS_IO_FORMAT_CHAR
/* cytlus-io:begin format_char */
static void cytlus_io_fmt_char(cytlus_io_fmt_sink *sink, uint32_t value, unsigned flags, size_t width) {
    unsigned char bytes[4];
    size_t len = cytlus_io_encode_utf8(value, bytes);
    cytlus_io_fmt_text(sink, bytes, len, flags, width, -1);
}
/* cytlus-io:end format_char */
#endif

#ifdef CYTLUS_IO_FORMAT_FLOAT
/* cytlus-io:begin format_float */
typedef struct {
    uint32_t word[40];
    int used;
} cytlus_io_fmt_float_big;

typedef struct {
    cytlus_io_fmt_float_big r, s;
    int negative, special, order;
} cytlus_io_fmt_float_ratio;

static void cytlus_io_fmt_float_mul(cytlus_io_fmt_float_big *a, uint32_t factor) {
    uint64_t carry = 0;
    for (int i = 0; i < a->used; ++i) {
        uint64_t product = (uint64_t)a->word[i] * factor + carry;
        a->word[i] = (uint32_t)product;
        carry = product >> 32;
    }
    if (carry != 0) a->word[a->used++] = (uint32_t)carry;
}

static int cytlus_io_fmt_float_cmp(const cytlus_io_fmt_float_big *a, const cytlus_io_fmt_float_big *b) {
    if (a->used != b->used) return a->used < b->used ? -1 : 1;
    for (int i = a->used - 1; i >= 0; --i) {
        if (a->word[i] != b->word[i]) return a->word[i] < b->word[i] ? -1 : 1;
    }
    return 0;
}

static void cytlus_io_fmt_float_sub(cytlus_io_fmt_float_big *a, const cytlus_io_fmt_float_big *b) {
    uint64_t borrow = 0;
    for (int i = 0; i < a->used; ++i) {
        uint64_t diff = (uint64_t)a->word[i] - borrow;
        if (i < b->used) diff -= b->word[i];
        a->word[i] = (uint32_t)diff;
        borrow = diff >> 63;
    }
    while (a->used > 0 && a->word[a->used - 1] == 0) --a->used;
}

static void cytlus_io_fmt_float_scale(cytlus_io_fmt_float_big *a, uint64_t value, int shift, int tens) {
    int start = shift / 32;
    a->word[start] = (uint32_t)value;
    a->word[start + 1] = (uint32_t)(value >> 32);
    a->used = start + (a->word[start + 1] != 0 ? 2 : 1);
    cytlus_io_fmt_float_mul(a, UINT32_C(1) << (shift % 32));
    while (tens >= 9) {
        cytlus_io_fmt_float_mul(a, 1000000000);
        tens -= 9;
    }
    while (tens-- > 0) cytlus_io_fmt_float_mul(a, 10);
}

static void cytlus_io_fmt_float_normalize(cytlus_io_fmt_float_ratio *ratio, double value) {
    union { double value; uint64_t bits; } repr = { value };
    int exponent = (int)((repr.bits >> 52) & 2047);
    uint64_t f = repr.bits & ((UINT64_C(1) << 52) - 1);
    ratio->negative = (int)(repr.bits >> 63);
    if (exponent == 2047) {
        ratio->special = f == 0 ? 1 : 2;
        if (f != 0) ratio->negative = 0;
        return;
    }
    if (exponent != 0) f |= UINT64_C(1) << 52;
    if (f == 0) return;
    int e = exponent == 0 ? -1074 : exponent - 1075;
    int binary = e - 1;
    for (uint64_t scan = f; scan != 0; scan >>= 1) ++binary;
    /* Bound log10(2) from below for positive orders and above for negative
       orders, so only the denominator ever needs an upward correction. */
    int k = binary >= 0 ? binary * 78913 / 262144 : -((-binary * 78914 + 262143) / 262144);
    cytlus_io_fmt_float_scale(&ratio->r, f, e > 0 ? e : 0, k < -1 ? -k - 1 : 0);
    cytlus_io_fmt_float_scale(&ratio->s, 1, e < 0 ? -e : 0, k >= 0 ? k + 1 : 0);
    while (cytlus_io_fmt_float_cmp(&ratio->r, &ratio->s) >= 0) {
        cytlus_io_fmt_float_mul(&ratio->s, 10);
        ++k;
    }
    ratio->order = k;
}

typedef struct {
    unsigned char digits[800];
    int count, order;
} cytlus_io_fmt_float_decimal;

static void cytlus_io_fmt_float_increment(cytlus_io_fmt_float_decimal *out) {
    while (out->count > 0 && out->digits[out->count - 1] == '9') --out->count;
    if (out->count == 0) {
        ++out->order;
        out->digits[out->count++] = '1';
    } else {
        ++out->digits[out->count - 1];
    }
}

static void cytlus_io_fmt_float_round(cytlus_io_fmt_float_decimal *out,
                                      cytlus_io_fmt_float_ratio *ratio, int limit) {
    if (limit < 0 || ratio->r.used == 0) return;
    out->order = ratio->order;
    /* An exact binary64 expansion ends within 767 significant digits.
       Extra precision is padding, never part of this array. */
    while (out->count < limit && ratio->r.used != 0) {
        unsigned char digit = '0';
        cytlus_io_fmt_float_mul(&ratio->r, 10);
        while (cytlus_io_fmt_float_cmp(&ratio->r, &ratio->s) >= 0) {
            cytlus_io_fmt_float_sub(&ratio->r, &ratio->s);
            ++digit;
        }
        out->digits[out->count++] = digit;
    }
    cytlus_io_fmt_float_mul(&ratio->r, 2);
    int cmp = cytlus_io_fmt_float_cmp(&ratio->r, &ratio->s);
    /* At limit zero the implicit retained digit is even. */
    int odd = out->count > 0 && (out->digits[out->count - 1] - '0') % 2 != 0;
    if (cmp > 0 || (cmp == 0 && odd)) cytlus_io_fmt_float_increment(out);
    while (out->count > 0 && out->digits[out->count - 1] == '0') --out->count;
    if (out->count == 0) out->order = 0;
}

static int cytlus_io_fmt_float_exponent(unsigned char *suffix, int order, int upper) {
    int magnitude = order < 0 ? -order : order;
    int n = 0;
    suffix[n++] = upper ? 'E' : 'e';
    suffix[n++] = order < 0 ? '-' : '+';
    if (magnitude >= 100) suffix[n++] = (unsigned char)('0' + magnitude / 100);
    suffix[n++] = (unsigned char)('0' + magnitude / 10 % 10);
    suffix[n++] = (unsigned char)('0' + magnitude % 10);
    return n;
}

/* Index zero is the first significant digit. Positions outside the
   stored interval are zero, including both sides of a rounded zero. */
static void cytlus_io_fmt_float_span(cytlus_io_fmt_sink *sink, const cytlus_io_fmt_float_decimal *number,
                                     int start, int length) {
    if (start < 0) {
        int zeros = -start < length ? -start : length;
        cytlus_io_fmt_pad(sink, '0', (size_t)zeros);
        length -= zeros;
        start = 0;
    }
    if (start < number->count) {
        int available = number->count - start;
        int n = available < length ? available : length;
        cytlus_io_fmt_put(sink, number->digits + start, (size_t)n);
        length -= n;
    }
    cytlus_io_fmt_pad(sink, '0', (size_t)length);
}

static void cytlus_io_fmt_float(cytlus_io_fmt_sink *sink, double value, char conversion,
                                unsigned flags, size_t width, int precision) {
    enum { left = 1, plus = 2, space = 4, alternate = 8, zero = 16 };
    cytlus_io_fmt_float_ratio ratio = {0};
    cytlus_io_fmt_float_decimal number = {0};
    cytlus_io_fmt_float_normalize(&ratio, value);
    int upper = conversion == 'F' || conversion == 'E' || conversion == 'G';
    int general = conversion == 'g' || conversion == 'G';
    int scientific = conversion == 'e' || conversion == 'E';
    if (precision < 0) precision = 6;
    if (general && precision == 0) precision = 1;
    int limit = general ? precision : scientific ? precision + 1 : ratio.order + 1 + precision;
    cytlus_io_fmt_float_round(&number, &ratio, limit);
    if (general) scientific = number.order < -4 || number.order >= precision;

    int point = scientific ? 1 : number.order + 1;
    int whole = point > 0 ? point : 1;
    int fraction = general ? precision - point : precision;
    if (general && !(flags & alternate)) {
        fraction = number.count > point ? number.count - point : 0;
    }
    int dot = fraction != 0 || (flags & alternate);
    unsigned char suffix[5];
    int tail = scientific ? cytlus_io_fmt_float_exponent(suffix, number.order, upper) : 0;
    unsigned char sign = ratio.negative ? '-' : (flags & plus) ? '+' : (flags & space) ? ' ' : 0;
    size_t length = (ratio.special ? 3 : (size_t)(whole + dot + fraction + tail)) + (sign != 0);
    size_t padding = width > length ? width - length : 0;
    int zeros = (flags & zero) && !(flags & left) && !ratio.special;
    if (!(flags & left) && !zeros) cytlus_io_fmt_pad(sink, ' ', padding);
    if (sign) cytlus_io_fmt_put(sink, &sign, 1);
    if (zeros) cytlus_io_fmt_pad(sink, '0', padding);
    if (ratio.special) {
        const char *word = ratio.special == 1 ? (upper ? "INF" : "inf") : (upper ? "NAN" : "nan");
        cytlus_io_fmt_put(sink, (const unsigned char *)word, 3);
    } else {
        cytlus_io_fmt_float_span(sink, &number, point - whole, whole);
        if (dot) cytlus_io_fmt_put(sink, (const unsigned char *)".", 1);
        cytlus_io_fmt_float_span(sink, &number, point, fraction);
        if (tail) cytlus_io_fmt_put(sink, suffix, (size_t)tail);
    }
    if (flags & left) cytlus_io_fmt_pad(sink, ' ', padding);
}
/* cytlus-io:end format_float */
#endif

/*
 * Standard input. Return codes: 0 Ok, 5 end of input, 6 empty buffer,
 * 7 read error, 8 line too long. Parsing: 0 Ok, 1 invalid, 2 out of range.
 * Once end of input is seen it is remembered, so later reads return it
 * without blocking again on a terminal.
 */
#ifdef CYTLUS_IO_READ_BYTE
/* cytlus-io:begin read_byte */
static int cytlus_io_stdin_eof = 0;
#ifdef _WIN32
/* Reading through a binary duplicate keeps CRLF and 0x1A intact without
   changing the mode of stdin, which external C code may rely on. */
static int cytlus_io_stdin_fd = -1;
static unsigned char cytlus_io_stdin_buf[4096];
static int cytlus_io_stdin_pos = 0;
static int cytlus_io_stdin_len = 0;

static int cytlus_io_stdin_fill(void) {
    int n;
    if (cytlus_io_stdin_fd < 0) {
        int original = _fileno(stdin);
        int copy;
        if (original < 0) {
            return 7;
        }
        copy = _dup(original);
        if (copy < 0) {
            return 7;
        }
        if (_setmode(copy, _O_BINARY) == -1) {
            _close(copy);
            return 7;
        }
        cytlus_io_stdin_fd = copy;
    }
    n = _read(cytlus_io_stdin_fd, cytlus_io_stdin_buf, (unsigned int)sizeof cytlus_io_stdin_buf);
    if (n < 0) {
        return 7;
    }
    if (n == 0) {
        cytlus_io_stdin_eof = 1;
        return 5;
    }
    cytlus_io_stdin_pos = 0;
    cytlus_io_stdin_len = n;
    return 0;
}
#endif

static int cytlus_io_read_byte(int *out) {
    if (cytlus_io_stdin_eof) {
        return 5;
    }
#ifdef _WIN32
    if (cytlus_io_stdin_pos == cytlus_io_stdin_len) {
        int status = cytlus_io_stdin_fill();
        if (status != 0) {
            return status;
        }
    }
    *out = cytlus_io_stdin_buf[cytlus_io_stdin_pos++];
    return 0;
#else
    {
        int c = getc(stdin);
        if (c == EOF) {
            if (ferror(stdin)) {
                return 7;
            }
            cytlus_io_stdin_eof = 1;
            return 5;
        }
        *out = c;
        return 0;
    }
#endif
}
/* cytlus-io:end read_byte */
#endif

#ifdef CYTLUS_IO_PEEK_BYTE
/* cytlus-io:begin peek_byte */
static int cytlus_io_peek_byte(int *out) {
    if (cytlus_io_stdin_eof) {
        return 5;
    }
#ifdef _WIN32
    if (cytlus_io_stdin_pos == cytlus_io_stdin_len) {
        int status = cytlus_io_stdin_fill();
        if (status != 0) {
            return status;
        }
    }
    *out = cytlus_io_stdin_buf[cytlus_io_stdin_pos];
    return 0;
#else
    {
        int c = getc(stdin);
        if (c == EOF) {
            if (ferror(stdin)) {
                return 7;
            }
            cytlus_io_stdin_eof = 1;
            return 5;
        }
        if (ungetc(c, stdin) == EOF) {
            return 7;
        }
        *out = c;
        return 0;
    }
#endif
}
/* cytlus-io:end peek_byte */
#endif

#ifdef CYTLUS_IO_READ
/* cytlus-io:begin read */
static int cytlus_io_read(unsigned char *ptr, size_t len, int64_t *out) {
    size_t n = 0;
    int status = 0;
    int c = 0;
    if (len == 0) {
        return 6;
    }
    /* Stopping after LF returns terminal input line by line. */
    while (n < len) {
        status = cytlus_io_read_byte(&c);
        if (status != 0) {
            break;
        }
        ptr[n++] = (unsigned char)c;
        if (c == '\n') {
            break;
        }
    }
    if (status == 7) {
        return 7;
    }
    if (n == 0) {
        return 5;
    }
    *out = (int64_t)n;
    return 0;
}
/* cytlus-io:end read */
#endif

#ifdef CYTLUS_IO_READ_LINE
/* cytlus-io:begin read_line */
static int cytlus_io_read_line(unsigned char *ptr, size_t len, int64_t *out) {
    size_t n = 0;
    int any = 0;
    int over = 0;
    int c = 0;
    int next = 0;
    if (len == 0) {
        return 6;
    }
    for (;;) {
        int status = cytlus_io_read_byte(&c);
        if (status == 7) {
            return 7;
        }
        if (status == 5) {
            if (!any) {
                return 5;
            }
            break;
        }
        any = 1;
        if (c == '\n') {
            break;
        }
        /* The CR test comes before storing, so a body that exactly fills
           the buffer still fits when it ends in CRLF. */
        if (c == '\r') {
            status = cytlus_io_peek_byte(&next);
            if (status == 7) {
                return 7;
            }
            if (status == 0 && next == '\n') {
                if (cytlus_io_read_byte(&next) != 0) {
                    return 7;
                }
                break;
            }
        }
        if (n < len) {
            ptr[n++] = (unsigned char)c;
        } else {
            over = 1;
        }
    }
    if (over) {
        return 8;
    }
    *out = (int64_t)n;
    return 0;
}
/* cytlus-io:end read_line */
#endif

#ifdef CYTLUS_IO_PARSE_DIGITS
/* cytlus-io:begin parse_digits */
/* strtoll is avoided: its whitespace depends on the locale, it accepts 0x
   prefixes in base 0 and saturates instead of reporting a format error. */
static int cytlus_io_parse_digits(const unsigned char *ptr, size_t len, int *negative, uint64_t *magnitude) {
    size_t start = 0;
    size_t end = len;
    int overflow = 0;
    uint64_t value = 0;
    while (start < end && (ptr[start] == ' ' || (ptr[start] >= '\t' && ptr[start] <= '\r'))) {
        ++start;
    }
    while (end > start && (ptr[end - 1] == ' ' || (ptr[end - 1] >= '\t' && ptr[end - 1] <= '\r'))) {
        --end;
    }
    *negative = 0;
    if (start < end && (ptr[start] == '+' || ptr[start] == '-')) {
        *negative = ptr[start] == '-';
        ++start;
    }
    if (start == end) {
        return 1;
    }
    /* Keep scanning after an overflow so that a format error still wins. */
    for (; start < end; ++start) {
        unsigned int digit;
        if (ptr[start] < '0' || ptr[start] > '9') {
            return 1;
        }
        digit = (unsigned int)(ptr[start] - '0');
        if (value > (UINT64_MAX - digit) / 10) {
            overflow = 1;
        } else {
            value = value * 10 + digit;
        }
    }
    *magnitude = value;
    return overflow ? 2 : 0;
}
/* cytlus-io:end parse_digits */
#endif

#ifdef CYTLUS_IO_PARSE_SIGNED
/* cytlus-io:begin parse_signed */
static int cytlus_io_parse_signed(const unsigned char *ptr, size_t len, int64_t min, int64_t max, int64_t *out) {
    int negative = 0;
    uint64_t magnitude = 0;
    int status = cytlus_io_parse_digits(ptr, len, &negative, &magnitude);
    if (status != 0) {
        return status;
    }
    if (negative) {
        /* Negating in uint64_t keeps INT64_MIN defined. */
        if (magnitude > (uint64_t)0 - (uint64_t)min) {
            return 2;
        }
        *out = magnitude == 0 ? 0 : -(int64_t)(magnitude - 1) - 1;
        return 0;
    }
    if (magnitude > (uint64_t)max) {
        return 2;
    }
    *out = (int64_t)magnitude;
    return 0;
}
/* cytlus-io:end parse_signed */
#endif

#ifdef CYTLUS_IO_PARSE_UNSIGNED
/* cytlus-io:begin parse_unsigned */
static int cytlus_io_parse_unsigned(const unsigned char *ptr, size_t len, uint64_t max, uint64_t *out) {
    int negative = 0;
    uint64_t magnitude = 0;
    int status = cytlus_io_parse_digits(ptr, len, &negative, &magnitude);
    /* A minus sign is a format error for unsigned targets, even with too many digits. */
    if (status == 1 || negative) {
        return 1;
    }
    if (status == 2 || magnitude > max) {
        return 2;
    }
    *out = magnitude;
    return 0;
}
/* cytlus-io:end parse_unsigned */
#endif

#ifdef CYTLUS_IO_PARSE_FLOAT
/* cytlus-io:begin parse_float */
typedef struct {
    unsigned char digits[800];
    int kind; /* 0 nonzero decimal, 1 signed zero, 2 quiet NaN, 3 infinity */
    int negative;
    int exponent;
    int tail_nonzero;
} cytlus_io_parse_float_normalized;

static int cytlus_io_parse_float_space(unsigned char c) {
    return c == ' ' || (c >= '\t' && c <= '\r');
}

static int cytlus_io_parse_float_digit(unsigned char c) {
    return c >= '0' && c <= '9';
}

/* Combine signed magnitudes before clamping: input positions can cancel an
   exponent far larger than 4096. No signed input-length arithmetic is used. */
static int cytlus_io_parse_float_exponent(uint64_t offset, int offset_negative,
                                          uint64_t power, int power_negative) {
    uint64_t magnitude;
    int negative = offset_negative;
    if (offset_negative == power_negative) {
        magnitude = offset > 4096 || power > 4096 ? 4096 : offset + power;
    } else if (offset >= power) {
        magnitude = offset - power;
    } else {
        magnitude = power - offset;
        negative = power_negative;
    }
    if (magnitude > 4096) magnitude = 4096;
    return negative ? -(int)magnitude : (int)magnitude;
}

static inline int cytlus_io_parse_float_normalize(const unsigned char *ptr, size_t len,
                                          int wide, cytlus_io_parse_float_normalized *out) {
    size_t start = 0, end = len, count = 0, before = 0, zeros = 0, kept = 0;
    uint64_t power = 0, offset;
    const uint64_t cap = (UINT64_C(1) << 63) + UINT64_C(4096);
    int dot = 0, power_negative = 0, offset_negative;
    cytlus_io_parse_float_normalized value = {{0}, 0, 0, 0, 0};
    while (start < end && cytlus_io_parse_float_space(ptr[start])) ++start;
    while (end > start && cytlus_io_parse_float_space(ptr[end - 1])) --end;
    if (start == end) return 1;
    if (end - start == 3 && ptr[start] == 'N' && ptr[start + 1] == 'a' && ptr[start + 2] == 'N') {
        value.kind = 2;
        *out = value;
        return 0;
    }
    if (ptr[start] == '+' || ptr[start] == '-') {
        value.negative = ptr[start] == '-';
        ++start;
    }
    if (end - start == 3 && ptr[start] == 'i' && ptr[start + 1] == 'n' && ptr[start + 2] == 'f') {
        /* +inf is deliberately excluded, while -inf is accepted. */
        if (start > 0 && ptr[start - 1] == '+') return 1;
        value.kind = 3;
        *out = value;
        return 0;
    }
    while (start < end) {
        unsigned char c = ptr[start];
        if (c == '.' && !dot) {
            dot = 1;
        } else if (cytlus_io_parse_float_digit(c)) {
            ++count;
            if (!dot) ++before;
            if (kept == 0 && c == '0') {
                ++zeros;
            } else if (kept < 800) {
                value.digits[kept++] = (unsigned char)(c - '0');
            } else if (c != '0') {
                value.tail_nonzero = 1;
            }
        } else {
            break;
        }
        ++start;
    }
    if (count == 0) return 1;
    if (start < end && (ptr[start] == 'e' || ptr[start] == 'E')) {
        size_t exponent_start;
        ++start;
        if (start < end && (ptr[start] == '+' || ptr[start] == '-')) {
            power_negative = ptr[start] == '-';
            ++start;
        }
        exponent_start = start;
        while (start < end && cytlus_io_parse_float_digit(ptr[start])) {
            unsigned int digit = (unsigned int)(ptr[start] - '0');
            power = power > (cap - digit) / 10 ? cap : power * 10 + digit;
            ++start;
        }
        if (start == exponent_start) return 1;
    }
    if (start != end) return 1;
    if (kept == 0) {
        value.kind = 1;
        *out = value;
        return 0;
    }
    /* D - Z - 1, with maximum magnitude 2^63 for admitted slice lengths. */
    offset_negative = before <= zeros;
    offset = offset_negative ? (uint64_t)(zeros - before) + 1 : (uint64_t)(before - zeros - 1);
    value.exponent = cytlus_io_parse_float_exponent(offset, offset_negative, power, power_negative);
    if (value.exponent < (wide ? -324 : -46) || value.exponent > (wide ? 308 : 38)) return 2;
    *out = value;
    return 0;
}
/* Base 10^9 words are little endian. A cache belongs to one conversion. */
typedef struct {
    uint32_t power[90];
    size_t used;
    int exponent;
    int valid;
} cytlus_io_parse_float_cache;

typedef struct {
    unsigned char digits[800];
    size_t length;
    int exponent;
} cytlus_io_parse_float_midpoint_value;

static inline void cytlus_io_parse_float_scale(cytlus_io_parse_float_cache *cache,
                                                uint32_t multiplier) {
    size_t i;
    uint64_t carry = 0;
    for (i = 0; i < cache->used; ++i) {
        uint64_t u = (uint64_t)cache->power[i] * multiplier + carry;
        cache->power[i] = (uint32_t)(u % UINT32_C(1000000000));
        carry = u / UINT32_C(1000000000);
    }
    if (carry) cache->power[cache->used++] = (uint32_t)carry;
}

static inline void cytlus_io_parse_float_power(cytlus_io_parse_float_cache *cache,
                                                int t) {
    unsigned remaining = (unsigned)(t < 0 ? -t : t);
    unsigned chunk = t < 0 ? 12 : 29;
    uint32_t base = t < 0 ? 5 : 2;
    uint32_t multiplier = t < 0 ? UINT32_C(244140625) : UINT32_C(536870912);
    cache->used = 1;
    cache->power[0] = 1;
    while (remaining >= chunk) {
        cytlus_io_parse_float_scale(cache, multiplier);
        remaining -= chunk;
    }
    multiplier = 1;
    while (remaining--) multiplier *= base;
    cytlus_io_parse_float_scale(cache, multiplier);
    cache->exponent = t;
    cache->valid = 1;
}

/* b is a nonnegative finite encoding; its upper neighbor may be virtual. */
static inline void cytlus_io_parse_float_midpoint(uint64_t b, int wide,
                    cytlus_io_parse_float_cache *cache,
                    cytlus_io_parse_float_midpoint_value *out) {
    unsigned p = wide ? 52 : 23;
    int bias = wide ? 1023 : 127;
    unsigned a = (unsigned)(b >> p);
    uint64_t m = b & ((UINT64_C(1) << p) - 1);
    uint64_t coefficient;
    uint32_t factors[2], product[90] = {0};
    size_t used, i, j;
    int t = (int)(a ? a : 1) - bias - (int)p - 1;
    if (a) m += UINT64_C(1) << p;
    coefficient = 2 * m + 1;
    if (!cache->valid || cache->exponent != t)
        cytlus_io_parse_float_power(cache, t);
    factors[0] = (uint32_t)(coefficient % UINT32_C(1000000000));
    factors[1] = (uint32_t)(coefficient / UINT32_C(1000000000));
    for (j = 0; j < 2; ++j) {
        uint64_t carry = 0;
        for (i = 0; i < cache->used; ++i) {
            uint64_t u = (uint64_t)cache->power[i] * factors[j] + product[i+j] + carry;
            product[i+j] = (uint32_t)(u % UINT32_C(1000000000));
            carry = u / UINT32_C(1000000000);
        }
        product[cache->used+j] = (uint32_t)carry;
    }
    used = cache->used + 2;
    while (used > 1 && product[used-1] == 0) --used;
    out->length = 0;
    for (i = used; i > 0; --i) {
        uint32_t divisor = UINT32_C(100000000);
        if (i == used) {
            while (divisor > product[i-1] && divisor > 1) divisor /= 10;
        }
        while (divisor) {
            out->digits[out->length++] = (unsigned char)((product[i-1] / divisor) % 10);
            divisor /= 10;
        }
    }
    out->exponent = (int)out->length - 1 + (t < 0 ? t : 0);
}

static inline int cytlus_io_parse_float_compare(
        const cytlus_io_parse_float_normalized *value,
        const cytlus_io_parse_float_midpoint_value *midpoint) {
    size_t i;
    if (value->exponent != midpoint->exponent)
        return value->exponent < midpoint->exponent ? -1 : 1;
    for (i = 0; i < 800; ++i) {
        unsigned char digit = i < midpoint->length ? midpoint->digits[i] : 0;
        if (value->digits[i] != digit)
            return value->digits[i] < digit ? -1 : 1;
    }
    return value->tail_nonzero ? 1 : 0;
}

static inline int cytlus_io_parse_float(const unsigned char *ptr, size_t len,
                                       int wide, uint64_t *out) {
    cytlus_io_parse_float_normalized value;
    cytlus_io_parse_float_cache cache = {{0}, 0, 0, 0};
    cytlus_io_parse_float_midpoint_value midpoint;
    uint64_t infinity = wide ? UINT64_C(0x7ff0000000000000) : UINT64_C(0x7f800000);
    uint64_t sign = wide ? UINT64_C(0x8000000000000000) : UINT64_C(0x80000000);
    uint64_t lo = 0, hi = infinity;
    int status = cytlus_io_parse_float_normalize(ptr, len, wide, &value);
    if (status) return status;
    if (value.kind) {
        uint64_t bits = value.kind == 1 ? 0 : infinity;
        if (value.kind == 2)
            bits |= wide ? UINT64_C(0x8000000000000) : UINT64_C(0x400000);
        *out = bits | (value.negative ? sign : 0);
        return 0;
    }
    while (lo < hi) {
        uint64_t b = lo + (hi - lo) / 2;
        int order;
        cytlus_io_parse_float_midpoint(b, wide, &cache, &midpoint);
        order = cytlus_io_parse_float_compare(&value, &midpoint);
        if (order < 0 || (order == 0 && (b & 1) == 0)) hi = b;
        else lo = b + 1;
    }
    if (lo == 0 || lo == infinity) return 2;
    *out = lo | (value.negative ? sign : 0);
    return 0;
}

/* cytlus-io:end parse_float */
#endif

#ifdef CYTLUS_IO_PARSE_F32
/* cytlus-io:begin parse_f32 */
static int cytlus_io_parse_f32(const unsigned char *ptr, size_t len, float *out) {
    uint64_t bits;
    int status = cytlus_io_parse_float(ptr, len, 0, &bits);
    if (!status) {
        union { uint32_t bits; float value; } result;
        result.bits = (uint32_t)bits;
        *out = result.value;
    }
    return status;
}
/* cytlus-io:end parse_f32 */
#endif

#ifdef CYTLUS_IO_PARSE_F64
/* cytlus-io:begin parse_f64 */
static int cytlus_io_parse_f64(const unsigned char *ptr, size_t len, double *out) {
    uint64_t bits;
    int status = cytlus_io_parse_float(ptr, len, 1, &bits);
    if (!status) {
        union { uint64_t bits; double value; } result;
        result.bits = bits;
        *out = result.value;
    }
    return status;
}
/* cytlus-io:end parse_f64 */
#endif
