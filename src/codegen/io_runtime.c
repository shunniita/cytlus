/*
 * Fragments embedded into generated C. Each section between
 * "cytlus-io:begin <name>" and "cytlus-io:end <name>" is copied only when needed,
 * with its cytlus_io_<name> identifier replaced by the name CNames.io allocated.
 * The including file provides <stdio.h> and, on Windows for write_bytes,
 * <limits.h>, <io.h> and <fcntl.h>; <stdint.h> for write_signed and
 * write_unsigned; <stdbool.h> for write_bool.
 *
 * Return codes: 0 Ok, 1 InvalidUtf8, 2 Write, 3 Flush.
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
