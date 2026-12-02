/* NumPy v2.5.4 npy_math_complex.c.src, npy_clog fallback operation order.
 * Derived from its BSD-licensed implementation; see LICENSE-numpy-complex.txt.
 * https://github.com/numpy/numpy/blob/v2.5.4/numpy/_core/src/npymath/npy_math_complex.c.src
 */
#ifndef GX_COMPLEX_SOURCE_H
#define GX_COMPLEX_SOURCE_H
#include <float.h>
#include <math.h>

#define GX_SOURCE_LOG(NAME,T,ABS,LOG,HYPOT,LDEXP,LOG1P,COPYSIGN,ATAN2,MAXIMUM,MINIMUM,DIGITS,LN2) \
static void NAME(T real, T imaginary, T *out_real, T *out_imaginary) { \
    T ax = ABS(real), ay = ABS(imaginary), rr; \
    if (ax > MAXIMUM/4 || ay > MAXIMUM/4) { \
        rr = LOG(HYPOT(ax/2, ay/2)) + LN2; \
    } else if (ax < MINIMUM && ay < MINIMUM) { \
        if (ax > 0 || ay > 0) { \
            rr = LOG(HYPOT(LDEXP(ax, DIGITS), LDEXP(ay, DIGITS))) - DIGITS*LN2; \
        } else { \
            rr = (T)-1 / real; \
            *out_real = COPYSIGN(rr, -1); \
            *out_imaginary = ATAN2(imaginary, real); \
            return; \
        } \
    } else { \
        T h = HYPOT(ax, ay); \
        if (0.71 <= h && h <= 1.73) { \
            T am = ax > ay ? ax : ay; \
            T an = ax > ay ? ay : ax; \
            rr = LOG1P((am-1)*(am+1)+an*an)/2; \
        } else { rr = LOG(h); } \
    } \
    *out_real = rr; \
    *out_imaginary = ATAN2(imaginary, real); \
}

GX_SOURCE_LOG(gx_source_log_f64,double,fabs,log,hypot,ldexp,log1p,copysign,atan2,
              DBL_MAX,DBL_MIN,DBL_MANT_DIG,0.693147180559945309417232121458176568)
GX_SOURCE_LOG(gx_source_log_f32,float,fabsf,logf,hypotf,ldexpf,log1pf,copysignf,atan2f,
              FLT_MAX,FLT_MIN,FLT_MANT_DIG,0.693147180559945309417232121458176568F)
#undef GX_SOURCE_LOG
#endif
