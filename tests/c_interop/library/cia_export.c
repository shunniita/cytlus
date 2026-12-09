#include "cia_export.h"
#include "cytlus_exports.h"

int32_t cia_apply_transform(int32_t value)
{
    return cytlus_transform(value) + 1;
}
