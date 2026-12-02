use super::*;
use pyo3::{
    exceptions::PyValueError,
    types::{PyList, PyStringMethods},
};

#[test]
fn storage_matches_python_ord_and_chr_without_surrogate_loss() -> PyResult<()> {
    Python::initialize();
    Python::attach(|py| {
        let examples = py.eval(c"['', 'A\\x00é中😀', '\\ud800', '\\ud800\\udc00', ''.join(chr(i) for i in range(256)), ''.join(chr(i) for i in range(0xd800,0xe000)), chr(0x10ffff)]", None, None)?;
        let expected = py.eval(c"lambda value: [ord(c) for c in value]", None, None)?;
        for text in examples.cast::<PyList>()?.iter() {
            let text = text.cast_into::<pyo3::types::PyString>()?;
            let points = code_points(&text)?;
            assert_eq!(points, expected.call1((&text,))?.extract::<Vec<u32>>()?);
            assert!(from_code_points(py, &points)?.as_any().eq(text.as_any())?);
        }
        Ok(())
    })
}

#[test]
fn storage_bypasses_subclass_encoding_iteration_and_length_hooks() -> PyResult<()> {
    Python::initialize();
    Python::attach(|py| {
        let source = py.eval(c"type('Text', (str,), dict(encode=lambda *a,**k: (_ for _ in ()).throw(AssertionError('encode')), __iter__=lambda *a: (_ for _ in ()).throw(AssertionError('iter')), __len__=lambda *a: (_ for _ in ()).throw(AssertionError('len')), __str__=lambda *a: (_ for _ in ()).throw(AssertionError('str'))))('A\\ud800😀')", None, None)?;
        let source = source.cast_into::<pyo3::types::PyString>()?;
        assert_eq!(code_points(&source)?, [65, 0xd800, 0x1f600]);
        assert_eq!(
            from_code_points(py, &[65, 0xd800, 0x1f600])?.code_point_len()?,
            3
        );
        assert!(
            matches!(from_code_points(py, &[0x110000]), Err(error) if error.is_instance_of::<PyValueError>(py))
        );
        Ok(())
    })
}

#[test]
fn owned_copies_survive_source_release_and_cross_thread_reads() -> PyResult<()> {
    Python::initialize();
    let source =
        Python::attach(|py| from_code_points(py, &[65, 0xd800, 0x10ffff]).map(Bound::unbind))?;
    let source = std::sync::Arc::new(source);
    let mut threads = Vec::new();
    for _ in 0..4 {
        let source = std::sync::Arc::clone(&source);
        threads.push(std::thread::spawn(move || -> PyResult<()> {
            Python::attach(|py| {
                let points = code_points(source.bind(py))?;
                let copy = from_code_points(py, &points)?;
                assert_eq!(code_points(&copy)?, [65, 0xd800, 0x10ffff]);
                Ok(())
            })
        }));
    }
    drop(source);
    for thread in threads {
        thread
            .join()
            .unwrap_or_else(|_| panic!("Unicode reader failed"))?;
    }
    Ok(())
}
