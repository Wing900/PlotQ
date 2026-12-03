/* Pure native-kernel closure guard; never used around Python/user callbacks. */
#include "scope.h"

int gx_numeric_scoped_kernel(void (*kernel)(void *), void *opaque, uint32_t *flags) {
    gx_scope scope;
    int status;
    if (kernel == 0 || opaque == 0 || flags == 0) return GX_DECLARATION;
    *flags = 0;
    status = gx_scope_begin(&scope);
    if (status != GX_OK) return status;
    kernel(opaque);
    return gx_scope_finish(&scope, flags);
}
