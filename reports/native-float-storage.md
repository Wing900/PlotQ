# Shared floating storage and weak coercion

The numeric layer now owns exact binary16/binary32-to-binary64 storage widening.
Integer bit operations preserve finite values, NaN payloads and signaling bits;
declaring an input does not perform its arithmetic cast. The explicit single to
double cast returns the quieted value and invalid status when required. Consumers
retain responsibility for source loop selection and host publication boundaries.

Weak Python scalar coercion is shared between color affine operations and the
new numeric stages. Its existing overflow-only publication rule is unchanged.
Signaling-NaN detection also uses bit operations to avoid modifying the floating
environment during classification.

The widening test covers every half pattern and both signs across every finite
single exponent with representative mantissas, plus explicit NaN payloads.
The independent raw transport and Asinh stage captures provide additional typed
cast/value/status evidence; their reports distinguish pure input declaration
from source operation publication. This shared primitive does not itself activate
a standard transform or formatter entrypoint.
