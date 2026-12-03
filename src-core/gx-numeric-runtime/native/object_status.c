/* Explicit object-loop status boundaries. No C stack spans user callbacks.
 * NumPy 2.5.4 ufunc_object.c clears before a nonempty object loop and reads
 * status only after successful completion. It does not restore user changes.
 */
#include "scope.h"
int gx_object_status_begin(void) {
    const int mask=FE_DIVBYZERO|FE_OVERFLOW|FE_UNDERFLOW|FE_INVALID;
    if (fetestexcept(mask) && feclearexcept(mask)!=0) return 1;
    return 0;
}
int gx_object_status_finish(uint32_t *flags) {
    if (!flags) return GX_DECLARATION;
    *flags=status_bits(fetestexcept(FE_DIVBYZERO|FE_OVERFLOW|FE_UNDERFLOW|FE_INVALID));
    return GX_OK;
}
