# Shared real expression leaves

The extension expression layer now uses native typed unary/binary leaves for base arrays. The caller supplies resolved loop dtype and retains user callback/expression order. Pure leaves own shape broadcasting and arithmetic while the shared environment scope restores FENV/errno; diagnostic publication occurs after the scope exits. No original NumPy numeric solver is used for a plain leaf.

The shared pure-bit NaN selector has moved from complex arithmetic into float_storage. Complex consumers retain a thin forwarding call and their exact operand-priority contract. Real array add/multiply explicitly select the source right-operand NaN priority. Half rint preserves signaling NaN bits without invalid status; other declared round loops preserve their own source behavior.

An independent 5118-case corpus covers primitive storage, unary/binary results and diagnostic flags. The original 28-difference audit is retained; the final original CLI probe now matches every record. The two existing complex arithmetic/reference groups also pass (19600 exact arithmetic plus ordering/clip cases), and CPU core/Python strict Clippy passes. The separate formatter ufunc orchestration and user-hook acceptance follow in a dependent commit.
