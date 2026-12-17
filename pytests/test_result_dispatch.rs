use std::ffi::CString;

use pyo3::{exceptions::PyValueError, prelude::*, wrap_pyfunction};

#[pyfunction]
fn ready(py: Python<'_>, fail: bool) -> PyResult<Bound<'_, PyAny>> {
    pyo3_async_runtimes::tokio::future_into_py(py, async move {
        if fail {
            Err(PyValueError::new_err("expected"))
        } else {
            Ok(42)
        }
    })
}

const TEST: &str = r#"
import asyncio
import threading

async def check(ready, fail, cancel):
    loop = asyncio.get_running_loop()
    original = loop.call_soon_threadsafe
    observed = []
    released = threading.Event()
    returned = asyncio.Event()

    def dispatch(callback, *args, **kwargs):
        # Force the loop to run the callback while the worker is still in
        # call_soon_threadsafe, without relying on interpreter shutdown timing.
        def run():
            try:
                callback(*args)
                observed.append(future.done())
                if cancel:
                    future.cancel()
            finally:
                released.set()

        handle = original(run, **kwargs)
        if released.wait(5):
            original(returned.set)
        return handle

    loop.call_soon_threadsafe = dispatch
    try:
        future = ready(fail)
        await asyncio.wait_for(returned.wait(), 5)
        assert observed == [False], observed
        if cancel:
            assert future.cancelled()
        elif fail:
            try:
                await asyncio.wait_for(future, 5)
            except ValueError as exc:
                assert str(exc) == "expected"
            else:
                raise AssertionError("missing exception")
        else:
            assert await asyncio.wait_for(future, 5) == 42
    finally:
        loop.call_soon_threadsafe = original

async def main(ready):
    errors = []
    asyncio.get_running_loop().set_exception_handler(lambda loop, ctx: errors.append(ctx))
    for fail in (False, True):
        await check(ready, fail, False)
        await check(ready, fail, True)
    assert await asyncio.wait_for(ready(False), 5) == 42
    assert not errors, errors
"#;

fn main() -> PyResult<()> {
    Python::initialize();
    Python::attach(|py| {
        let module = PyModule::from_code(
            py,
            &CString::new(TEST).unwrap(),
            c"test_result_dispatch.py",
            c"test_result_dispatch",
        )?;
        let test = module.call_method1("main", (wrap_pyfunction!(ready, py)?,))?;
        py.import("asyncio")?.call_method1("run", (test,))?;
        Ok(())
    })
}
