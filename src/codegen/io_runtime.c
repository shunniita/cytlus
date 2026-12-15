/*
 * Fragments embedded into generated C. Each section between
 * "cytlus-io:begin <name>" and "cytlus-io:end <name>" is copied only when needed,
 * with its cytlus_io_<name> identifier replaced by the name CNames.io allocated.
 * The including file provides <stdio.h> and, on Windows for write_bytes,
 * <limits.h>, <io.h> and <fcntl.h>.
 *
 * Return codes: 0 Ok, 1 InvalidUtf8, 2 Write, 3 Flush.
 * Stream ids: 0 stdout, 1 stderr.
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
