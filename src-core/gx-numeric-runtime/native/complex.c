/* Explicit system complex-log probe. No solver selects this without acceptance. */
#include <complex.h>
#include <stddef.h>
#include "scope.h"
#include "complex_source.h"

#ifdef _MSC_VER
#define GX_COMPLEX64(real, imaginary) _Cbuild(real, imaginary)
#define GX_COMPLEX32(real, imaginary) _FCbuild(real, imaginary)
#else
#define GX_COMPLEX64(real, imaginary) CMPLX(real, imaginary)
#define GX_COMPLEX32(real, imaginary) CMPLXF(real, imaginary)
#endif

int gx_complex_log_f64(uint32_t implementation, const double (*input)[2], size_t count,
                       double (*output)[2], uint32_t *flags) {
    if (!flags || implementation > 1 || (count && (!input || !output))) return GX_DECLARATION;
    gx_scope scope;
    int code = gx_scope_begin(&scope);
    if (code != GX_OK) return code;
    for (size_t i = 0; i < count; ++i) {
        if (implementation == 1) {
            gx_source_log_f64(input[i][0], input[i][1], &output[i][0], &output[i][1]);
            continue;
        }
#ifdef _MSC_VER
        _Dcomplex result = clog(GX_COMPLEX64(input[i][0], input[i][1]));
#else
        double complex result = clog(GX_COMPLEX64(input[i][0], input[i][1]));
#endif
        output[i][0] = creal(result);
        output[i][1] = cimag(result);
    }
    return gx_scope_finish(&scope, flags);
}

int gx_complex_log_f32(uint32_t implementation, const float (*input)[2], size_t count,
                       float (*output)[2], uint32_t *flags) {
    if (!flags || implementation > 1 || (count && (!input || !output))) return GX_DECLARATION;
    gx_scope scope;
    int code = gx_scope_begin(&scope);
    if (code != GX_OK) return code;
    for (size_t i = 0; i < count; ++i) {
        if (implementation == 1) {
            gx_source_log_f32(input[i][0], input[i][1], &output[i][0], &output[i][1]);
            continue;
        }
#ifdef _MSC_VER
        _Fcomplex result = clogf(GX_COMPLEX32(input[i][0], input[i][1]));
#else
        float complex result = clogf(GX_COMPLEX32(input[i][0], input[i][1]));
#endif
        output[i][0] = crealf(result);
        output[i][1] = cimagf(result);
    }
    return gx_scope_finish(&scope, flags);
}
