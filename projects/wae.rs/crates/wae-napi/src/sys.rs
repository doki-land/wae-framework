//! Node-API C ABI + runtime symbol table (napi-sys `dyn-symbols` model).
//!
//! Compile-time: no link against node.exe.
//! Load-time: resolve `napi_*` from the host process via libloading.

#![allow(non_camel_case_types, non_upper_case_globals, dead_code, static_mut_refs)]
#![allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
#![allow(unsafe_op_in_unsafe_fn)]

use std::{ffi::c_void, os::raw::c_char, sync::OnceLock};

use libloading::Library;

pub type napi_env = *mut c_void;
pub type napi_value = *mut c_void;
pub type napi_callback_info = *mut c_void;
pub type napi_status = i32;

pub const napi_ok: napi_status = 0;
pub const napi_undefined: i32 = 0;
pub const napi_null: i32 = 1;
pub const napi_boolean: i32 = 2;
pub const napi_number: i32 = 3;
pub const napi_string: i32 = 4;
pub const napi_symbol: i32 = 5;
pub const napi_object: i32 = 6;
pub const napi_function: i32 = 7;
pub const napi_external: i32 = 8;
pub const napi_bigint: i32 = 9;

/// `napi_typedarray_type`：`Uint8Array` 的取值。
pub const napi_uint8_array: i32 = 1;

pub type napi_callback = Option<unsafe extern "C" fn(env: napi_env, info: napi_callback_info) -> napi_value>;

type FnGetCbInfo =
    unsafe extern "C" fn(napi_env, napi_callback_info, *mut usize, *mut napi_value, *mut napi_value, *mut *mut c_void) -> napi_status;
type FnCreateFunction = unsafe extern "C" fn(napi_env, *const c_char, usize, napi_callback, *mut c_void, *mut napi_value) -> napi_status;
type FnSetNamed = unsafe extern "C" fn(napi_env, napi_value, *const c_char, napi_value) -> napi_status;
type FnGetNamed = unsafe extern "C" fn(napi_env, napi_value, *const c_char, *mut napi_value) -> napi_status;
type FnTypeof = unsafe extern "C" fn(napi_env, napi_value, *mut i32) -> napi_status;
type FnGetString = unsafe extern "C" fn(napi_env, napi_value, *mut c_char, usize, *mut usize) -> napi_status;
type FnCreateString = unsafe extern "C" fn(napi_env, *const c_char, usize, *mut napi_value) -> napi_status;
type FnGetBool = unsafe extern "C" fn(napi_env, napi_value, *mut bool) -> napi_status;
type FnGetDouble = unsafe extern "C" fn(napi_env, napi_value, *mut f64) -> napi_status;
type FnGetI64 = unsafe extern "C" fn(napi_env, napi_value, *mut i64) -> napi_status;
type FnCreateDouble = unsafe extern "C" fn(napi_env, f64, *mut napi_value) -> napi_status;
type FnCreateI64 = unsafe extern "C" fn(napi_env, i64, *mut napi_value) -> napi_status;
type FnCreateBigintI64 = unsafe extern "C" fn(napi_env, i64, *mut napi_value) -> napi_status;
type FnCreateBigintU64 = unsafe extern "C" fn(napi_env, u64, *mut napi_value) -> napi_status;
type FnGetBigintI64 = unsafe extern "C" fn(napi_env, napi_value, *mut i64, *mut bool) -> napi_status;
type FnGetBigintU64 = unsafe extern "C" fn(napi_env, napi_value, *mut u64, *mut bool) -> napi_status;
type FnIsTypedarray = unsafe extern "C" fn(napi_env, napi_value, *mut bool) -> napi_status;
type FnGetTypedarrayInfo =
    unsafe extern "C" fn(napi_env, napi_value, *mut i32, *mut usize, *mut *mut c_void, *mut napi_value, *mut usize) -> napi_status;
type FnCreateArraybuffer = unsafe extern "C" fn(napi_env, usize, *mut *mut c_void, *mut napi_value) -> napi_status;
type FnCreateTypedarray = unsafe extern "C" fn(napi_env, i32, usize, napi_value, usize, *mut napi_value) -> napi_status;
type FnGetBoolean = unsafe extern "C" fn(napi_env, bool, *mut napi_value) -> napi_status;
type FnCreateObject = unsafe extern "C" fn(napi_env, *mut napi_value) -> napi_status;
type FnCreateArray = unsafe extern "C" fn(napi_env, usize, *mut napi_value) -> napi_status;
type FnSetElement = unsafe extern "C" fn(napi_env, napi_value, u32, napi_value) -> napi_status;
type FnThrowError = unsafe extern "C" fn(napi_env, *const c_char, *const c_char) -> napi_status;
type FnGetUndefined = unsafe extern "C" fn(napi_env, *mut napi_value) -> napi_status;
type FnGetNull = unsafe extern "C" fn(napi_env, *mut napi_value) -> napi_status;
type FnIsArray = unsafe extern "C" fn(napi_env, napi_value, *mut bool) -> napi_status;
type FnGetElement = unsafe extern "C" fn(napi_env, napi_value, u32, *mut napi_value) -> napi_status;
type FnGetPropertyNames = unsafe extern "C" fn(napi_env, napi_value, *mut napi_value) -> napi_status;
type FnCreateError = unsafe extern "C" fn(napi_env, napi_value, napi_value, *mut napi_value) -> napi_status;
type FnThrow = unsafe extern "C" fn(napi_env, napi_value) -> napi_status;
pub type napi_deferred = *mut c_void;
pub type napi_async_work = *mut c_void;
pub type napi_async_execute_callback = unsafe extern "C" fn(napi_env, *mut c_void);
pub type napi_async_complete_callback = unsafe extern "C" fn(napi_env, napi_status, *mut c_void);
type FnCreatePromise = unsafe extern "C" fn(napi_env, *mut napi_deferred, *mut napi_value) -> napi_status;
type FnResolveDeferred = unsafe extern "C" fn(napi_env, napi_deferred, napi_value) -> napi_status;
type FnRejectDeferred = unsafe extern "C" fn(napi_env, napi_deferred, napi_value) -> napi_status;
type FnCreateAsyncWork = unsafe extern "C" fn(
    napi_env,
    napi_value,
    napi_value,
    napi_async_execute_callback,
    napi_async_complete_callback,
    *mut c_void,
    *mut napi_async_work,
) -> napi_status;
type FnQueueAsyncWork = unsafe extern "C" fn(napi_env, napi_async_work) -> napi_status;
type FnDeleteAsyncWork = unsafe extern "C" fn(napi_env, napi_async_work) -> napi_status;
pub type napi_finalize = unsafe extern "C" fn(napi_env, *mut c_void, *mut c_void);
/// `napi_property_descriptor`：`napi_define_class` 的方法/访问器表项。
#[repr(C)]
pub struct napi_property_descriptor {
    pub utf8name: *const c_char,
    pub name: napi_value,
    pub method: napi_callback,
    pub getter: napi_callback,
    pub setter: napi_callback,
    pub value: napi_value,
    pub attributes: i32,
    pub data: *mut c_void,
}
type FnDefineClass = unsafe extern "C" fn(
    napi_env,
    *const c_char,
    usize,
    napi_callback,
    *mut c_void,
    usize,
    *const napi_property_descriptor,
    *mut napi_value,
) -> napi_status;
type FnWrap = unsafe extern "C" fn(napi_env, napi_value, *mut c_void, napi_finalize, *mut c_void, *mut napi_value) -> napi_status;
type FnUnwrap = unsafe extern "C" fn(napi_env, napi_value, *mut *mut c_void) -> napi_status;
type FnGetNewTarget = unsafe extern "C" fn(napi_env, napi_callback_info, *mut napi_value) -> napi_status;

// Typed stubs matching each function signature.
unsafe extern "C" fn stub_get_cb_info(
    _: napi_env,
    _: napi_callback_info,
    _: *mut usize,
    _: *mut napi_value,
    _: *mut napi_value,
    _: *mut *mut c_void,
) -> napi_status {
    eprintln!("Node-API symbol napi_get_cb_info has not been loaded");
    1
}
unsafe extern "C" fn stub_create_function(
    _: napi_env,
    _: *const c_char,
    _: usize,
    _: napi_callback,
    _: *mut c_void,
    _: *mut napi_value,
) -> napi_status {
    eprintln!("Node-API symbol napi_create_function has not been loaded");
    1
}
unsafe extern "C" fn stub_set_named(_: napi_env, _: napi_value, _: *const c_char, _: napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_set_named_property has not been loaded");
    1
}
unsafe extern "C" fn stub_get_named(_: napi_env, _: napi_value, _: *const c_char, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_get_named_property has not been loaded");
    1
}
unsafe extern "C" fn stub_typeof(_: napi_env, _: napi_value, _: *mut i32) -> napi_status {
    eprintln!("Node-API symbol napi_typeof has not been loaded");
    1
}
unsafe extern "C" fn stub_get_string(_: napi_env, _: napi_value, _: *mut c_char, _: usize, _: *mut usize) -> napi_status {
    eprintln!("Node-API symbol napi_get_value_string_utf8 has not been loaded");
    1
}
unsafe extern "C" fn stub_create_string(_: napi_env, _: *const c_char, _: usize, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_create_string_utf8 has not been loaded");
    1
}
unsafe extern "C" fn stub_get_bool(_: napi_env, _: napi_value, _: *mut bool) -> napi_status {
    eprintln!("Node-API symbol napi_get_value_bool has not been loaded");
    1
}
unsafe extern "C" fn stub_get_double(_: napi_env, _: napi_value, _: *mut f64) -> napi_status {
    eprintln!("Node-API symbol napi_get_value_double has not been loaded");
    1
}
unsafe extern "C" fn stub_get_i64(_: napi_env, _: napi_value, _: *mut i64) -> napi_status {
    eprintln!("Node-API symbol napi_get_value_int64 has not been loaded");
    1
}
unsafe extern "C" fn stub_create_double(_: napi_env, _: f64, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_create_double has not been loaded");
    1
}
unsafe extern "C" fn stub_create_i64(_: napi_env, _: i64, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_create_int64 has not been loaded");
    1
}
unsafe extern "C" fn stub_get_boolean(_: napi_env, _: bool, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_get_boolean has not been loaded");
    1
}
unsafe extern "C" fn stub_create_object(_: napi_env, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_create_object has not been loaded");
    1
}
unsafe extern "C" fn stub_create_array(_: napi_env, _: usize, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_create_array_with_length has not been loaded");
    1
}
unsafe extern "C" fn stub_set_element(_: napi_env, _: napi_value, _: u32, _: napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_set_element has not been loaded");
    1
}
unsafe extern "C" fn stub_throw_error(_: napi_env, _: *const c_char, _: *const c_char) -> napi_status {
    eprintln!("Node-API symbol napi_throw_error has not been loaded");
    1
}
unsafe extern "C" fn stub_get_undefined(_: napi_env, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_get_undefined has not been loaded");
    1
}
unsafe extern "C" fn stub_get_null(_: napi_env, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_get_null has not been loaded");
    1
}
unsafe extern "C" fn stub_is_array(_: napi_env, _: napi_value, _: *mut bool) -> napi_status {
    eprintln!("Node-API symbol napi_is_array has not been loaded");
    1
}
unsafe extern "C" fn stub_get_element(_: napi_env, _: napi_value, _: u32, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_get_element has not been loaded");
    1
}
unsafe extern "C" fn stub_get_property_names(_: napi_env, _: napi_value, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_get_property_names has not been loaded");
    1
}
unsafe extern "C" fn stub_create_error(_: napi_env, _: napi_value, _: napi_value, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_create_error has not been loaded");
    1
}
unsafe extern "C" fn stub_throw(_: napi_env, _: napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_throw has not been loaded");
    1
}
unsafe extern "C" fn stub_create_promise(_: napi_env, _: *mut napi_deferred, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_create_promise has not been loaded");
    1
}
unsafe extern "C" fn stub_resolve_deferred(_: napi_env, _: napi_deferred, _: napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_resolve_deferred has not been loaded");
    1
}
unsafe extern "C" fn stub_reject_deferred(_: napi_env, _: napi_deferred, _: napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_reject_deferred has not been loaded");
    1
}
unsafe extern "C" fn stub_create_async_work(
    _: napi_env,
    _: napi_value,
    _: napi_value,
    _: napi_async_execute_callback,
    _: napi_async_complete_callback,
    _: *mut c_void,
    _: *mut napi_async_work,
) -> napi_status {
    eprintln!("Node-API symbol napi_create_async_work has not been loaded");
    1
}
unsafe extern "C" fn stub_queue_async_work(_: napi_env, _: napi_async_work) -> napi_status {
    eprintln!("Node-API symbol napi_queue_async_work has not been loaded");
    1
}
unsafe extern "C" fn stub_delete_async_work(_: napi_env, _: napi_async_work) -> napi_status {
    eprintln!("Node-API symbol napi_delete_async_work has not been loaded");
    1
}
unsafe extern "C" fn stub_define_class(
    _: napi_env,
    _: *const c_char,
    _: usize,
    _: napi_callback,
    _: *mut c_void,
    _: usize,
    _: *const napi_property_descriptor,
    _: *mut napi_value,
) -> napi_status {
    eprintln!("Node-API symbol napi_define_class has not been loaded");
    1
}
unsafe extern "C" fn stub_wrap(
    _: napi_env,
    _: napi_value,
    _: *mut c_void,
    _: napi_finalize,
    _: *mut c_void,
    _: *mut napi_value,
) -> napi_status {
    eprintln!("Node-API symbol napi_wrap has not been loaded");
    1
}
unsafe extern "C" fn stub_unwrap(_: napi_env, _: napi_value, _: *mut *mut c_void) -> napi_status {
    eprintln!("Node-API symbol napi_unwrap has not been loaded");
    1
}
unsafe extern "C" fn stub_get_new_target(_: napi_env, _: napi_callback_info, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_get_new_target has not been loaded");
    1
}
unsafe extern "C" fn stub_create_bigint_i64(_: napi_env, _: i64, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_create_bigint_int64 has not been loaded");
    1
}
unsafe extern "C" fn stub_create_bigint_u64(_: napi_env, _: u64, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_create_bigint_uint64 has not been loaded");
    1
}
unsafe extern "C" fn stub_get_bigint_i64(_: napi_env, _: napi_value, _: *mut i64, _: *mut bool) -> napi_status {
    eprintln!("Node-API symbol napi_get_value_bigint_int64 has not been loaded");
    1
}
unsafe extern "C" fn stub_get_bigint_u64(_: napi_env, _: napi_value, _: *mut u64, _: *mut bool) -> napi_status {
    eprintln!("Node-API symbol napi_get_value_bigint_uint64 has not been loaded");
    1
}
unsafe extern "C" fn stub_is_typedarray(_: napi_env, _: napi_value, _: *mut bool) -> napi_status {
    eprintln!("Node-API symbol napi_is_typedarray has not been loaded");
    1
}
unsafe extern "C" fn stub_get_typedarray_info(
    _: napi_env,
    _: napi_value,
    _: *mut i32,
    _: *mut usize,
    _: *mut *mut c_void,
    _: *mut napi_value,
    _: *mut usize,
) -> napi_status {
    eprintln!("Node-API symbol napi_get_typedarray_info has not been loaded");
    1
}
unsafe extern "C" fn stub_create_arraybuffer(_: napi_env, _: usize, _: *mut *mut c_void, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_create_arraybuffer has not been loaded");
    1
}
unsafe extern "C" fn stub_create_typedarray(_: napi_env, _: i32, _: usize, _: napi_value, _: usize, _: *mut napi_value) -> napi_status {
    eprintln!("Node-API symbol napi_create_typedarray has not been loaded");
    1
}

struct NapiTable {
    napi_get_cb_info: FnGetCbInfo,
    napi_create_function: FnCreateFunction,
    napi_set_named_property: FnSetNamed,
    napi_get_named_property: FnGetNamed,
    napi_typeof: FnTypeof,
    napi_get_value_string_utf8: FnGetString,
    napi_create_string_utf8: FnCreateString,
    napi_get_value_bool: FnGetBool,
    napi_get_value_double: FnGetDouble,
    napi_get_value_int64: FnGetI64,
    napi_create_double: FnCreateDouble,
    napi_create_int64: FnCreateI64,
    napi_create_bigint_int64: FnCreateBigintI64,
    napi_create_bigint_uint64: FnCreateBigintU64,
    napi_get_value_bigint_int64: FnGetBigintI64,
    napi_get_value_bigint_uint64: FnGetBigintU64,
    napi_is_typedarray: FnIsTypedarray,
    napi_get_typedarray_info: FnGetTypedarrayInfo,
    napi_create_arraybuffer: FnCreateArraybuffer,
    napi_create_typedarray: FnCreateTypedarray,
    napi_get_boolean: FnGetBoolean,
    napi_create_object: FnCreateObject,
    napi_create_array_with_length: FnCreateArray,
    napi_set_element: FnSetElement,
    napi_throw_error: FnThrowError,
    napi_get_undefined: FnGetUndefined,
    napi_get_null: FnGetNull,
    napi_is_array: FnIsArray,
    napi_get_element: FnGetElement,
    napi_get_property_names: FnGetPropertyNames,
    napi_create_error: FnCreateError,
    napi_throw: FnThrow,
    napi_create_promise: FnCreatePromise,
    napi_resolve_deferred: FnResolveDeferred,
    napi_reject_deferred: FnRejectDeferred,
    napi_create_async_work: FnCreateAsyncWork,
    napi_queue_async_work: FnQueueAsyncWork,
    napi_delete_async_work: FnDeleteAsyncWork,
    napi_define_class: FnDefineClass,
    napi_wrap: FnWrap,
    napi_unwrap: FnUnwrap,
    napi_get_new_target: FnGetNewTarget,
}

static mut NAPI: NapiTable = NapiTable {
    napi_get_cb_info: stub_get_cb_info,
    napi_create_function: stub_create_function,
    napi_set_named_property: stub_set_named,
    napi_get_named_property: stub_get_named,
    napi_typeof: stub_typeof,
    napi_get_value_string_utf8: stub_get_string,
    napi_create_string_utf8: stub_create_string,
    napi_get_value_bool: stub_get_bool,
    napi_get_value_double: stub_get_double,
    napi_get_value_int64: stub_get_i64,
    napi_create_double: stub_create_double,
    napi_create_int64: stub_create_i64,
    napi_create_bigint_int64: stub_create_bigint_i64,
    napi_create_bigint_uint64: stub_create_bigint_u64,
    napi_get_value_bigint_int64: stub_get_bigint_i64,
    napi_get_value_bigint_uint64: stub_get_bigint_u64,
    napi_is_typedarray: stub_is_typedarray,
    napi_get_typedarray_info: stub_get_typedarray_info,
    napi_create_arraybuffer: stub_create_arraybuffer,
    napi_create_typedarray: stub_create_typedarray,
    napi_get_boolean: stub_get_boolean,
    napi_create_object: stub_create_object,
    napi_create_array_with_length: stub_create_array,
    napi_set_element: stub_set_element,
    napi_throw_error: stub_throw_error,
    napi_get_undefined: stub_get_undefined,
    napi_get_null: stub_get_null,
    napi_is_array: stub_is_array,
    napi_get_element: stub_get_element,
    napi_get_property_names: stub_get_property_names,
    napi_create_error: stub_create_error,
    napi_throw: stub_throw,
    napi_create_promise: stub_create_promise,
    napi_resolve_deferred: stub_resolve_deferred,
    napi_reject_deferred: stub_reject_deferred,
    napi_create_async_work: stub_create_async_work,
    napi_queue_async_work: stub_queue_async_work,
    napi_delete_async_work: stub_delete_async_work,
    napi_define_class: stub_define_class,
    napi_wrap: stub_wrap,
    napi_unwrap: stub_unwrap,
    napi_get_new_target: stub_get_new_target,
};

static HOST: OnceLock<Library> = OnceLock::new();

unsafe fn load_symbol(host: &Library, name: &'static [u8]) -> Option<*mut c_void> {
    match unsafe { host.get::<unsafe extern "C" fn()>(name) } {
        Ok(symbol) => unsafe { symbol.try_as_raw_ptr() },
        Err(_) => None,
    }
}

#[cfg(windows)]
unsafe fn test_library(
    lib: Result<libloading::os::windows::Library, libloading::Error>,
) -> Result<libloading::os::windows::Library, libloading::Error> {
    let lib = lib?;
    match unsafe { lib.get::<*mut c_void>(b"napi_create_object\0") } {
        Ok(_) => Ok(lib),
        Err(err) => Err(err),
    }
}

fn find_host() -> Result<Library, libloading::Error> {
    #[cfg(windows)]
    unsafe {
        test_library(libloading::os::windows::Library::this())
            .or_else(|_| test_library(libloading::os::windows::Library::open_already_loaded("libnode")))
            .or_else(|_| test_library(libloading::os::windows::Library::open_already_loaded("node")))
            .or_else(|_| test_library(libloading::os::windows::Library::new("node")))
            .or_else(|_| test_library(libloading::os::windows::Library::new("libnode")))
            .map(Into::into)
    }
    #[cfg(unix)]
    {
        // libloading 0.9：unix 上 `Library::this` 为安全函数。
        Ok(libloading::os::unix::Library::this().into())
    }
}

unsafe fn fill_table(host: &Library) {
    macro_rules! load_one {
        ($field:ident, $bytes:expr, $ty:ty) => {
            if let Some(ptr) = load_symbol(host, $bytes) {
                NAPI.$field = std::mem::transmute::<*mut c_void, $ty>(ptr);
            }
        };
    }

    load_one!(napi_get_cb_info, b"napi_get_cb_info\0", FnGetCbInfo);
    load_one!(napi_create_function, b"napi_create_function\0", FnCreateFunction);
    load_one!(napi_set_named_property, b"napi_set_named_property\0", FnSetNamed);
    load_one!(napi_get_named_property, b"napi_get_named_property\0", FnGetNamed);
    load_one!(napi_typeof, b"napi_typeof\0", FnTypeof);
    load_one!(napi_get_value_string_utf8, b"napi_get_value_string_utf8\0", FnGetString);
    load_one!(napi_create_string_utf8, b"napi_create_string_utf8\0", FnCreateString);
    load_one!(napi_get_value_bool, b"napi_get_value_bool\0", FnGetBool);
    load_one!(napi_get_value_double, b"napi_get_value_double\0", FnGetDouble);
    load_one!(napi_get_value_int64, b"napi_get_value_int64\0", FnGetI64);
    load_one!(napi_create_double, b"napi_create_double\0", FnCreateDouble);
    load_one!(napi_create_int64, b"napi_create_int64\0", FnCreateI64);
    load_one!(napi_create_bigint_int64, b"napi_create_bigint_int64\0", FnCreateBigintI64);
    load_one!(napi_create_bigint_uint64, b"napi_create_bigint_uint64\0", FnCreateBigintU64);
    load_one!(napi_get_value_bigint_int64, b"napi_get_value_bigint_int64\0", FnGetBigintI64);
    load_one!(napi_get_value_bigint_uint64, b"napi_get_value_bigint_uint64\0", FnGetBigintU64);
    load_one!(napi_is_typedarray, b"napi_is_typedarray\0", FnIsTypedarray);
    load_one!(napi_get_typedarray_info, b"napi_get_typedarray_info\0", FnGetTypedarrayInfo);
    load_one!(napi_create_arraybuffer, b"napi_create_arraybuffer\0", FnCreateArraybuffer);
    load_one!(napi_create_typedarray, b"napi_create_typedarray\0", FnCreateTypedarray);
    load_one!(napi_get_boolean, b"napi_get_boolean\0", FnGetBoolean);
    load_one!(napi_create_object, b"napi_create_object\0", FnCreateObject);
    load_one!(napi_create_array_with_length, b"napi_create_array_with_length\0", FnCreateArray);
    load_one!(napi_set_element, b"napi_set_element\0", FnSetElement);
    load_one!(napi_throw_error, b"napi_throw_error\0", FnThrowError);
    load_one!(napi_get_undefined, b"napi_get_undefined\0", FnGetUndefined);
    load_one!(napi_get_null, b"napi_get_null\0", FnGetNull);
    load_one!(napi_is_array, b"napi_is_array\0", FnIsArray);
    load_one!(napi_get_element, b"napi_get_element\0", FnGetElement);
    load_one!(napi_get_property_names, b"napi_get_property_names\0", FnGetPropertyNames);
    load_one!(napi_create_error, b"napi_create_error\0", FnCreateError);
    load_one!(napi_throw, b"napi_throw\0", FnThrow);
    load_one!(napi_create_promise, b"napi_create_promise\0", FnCreatePromise);
    load_one!(napi_resolve_deferred, b"napi_resolve_deferred\0", FnResolveDeferred);
    load_one!(napi_reject_deferred, b"napi_reject_deferred\0", FnRejectDeferred);
    load_one!(napi_create_async_work, b"napi_create_async_work\0", FnCreateAsyncWork);
    load_one!(napi_queue_async_work, b"napi_queue_async_work\0", FnQueueAsyncWork);
    load_one!(napi_delete_async_work, b"napi_delete_async_work\0", FnDeleteAsyncWork);
    load_one!(napi_define_class, b"napi_define_class\0", FnDefineClass);
    load_one!(napi_wrap, b"napi_wrap\0", FnWrap);
    load_one!(napi_unwrap, b"napi_unwrap\0", FnUnwrap);
    load_one!(napi_get_new_target, b"napi_get_new_target\0", FnGetNewTarget);
}

/// Resolve N-API symbols from the host. Idempotent; call from module init.
pub fn setup() {
    let _ = HOST.get_or_init(|| {
        let host = find_host().unwrap_or_else(|err| {
            panic!("failed to locate Node host for N-API symbols: {err}");
        });
        unsafe {
            fill_table(&host);
        }
        host
    });
}

#[inline]
pub unsafe fn napi_get_cb_info(
    env: napi_env,
    cbinfo: napi_callback_info,
    argc: *mut usize,
    argv: *mut napi_value,
    this_arg: *mut napi_value,
    data: *mut *mut c_void,
) -> napi_status {
    (NAPI.napi_get_cb_info)(env, cbinfo, argc, argv, this_arg, data)
}

#[inline]
pub unsafe fn napi_create_function(
    env: napi_env,
    utf8name: *const c_char,
    length: usize,
    cb: napi_callback,
    data: *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    (NAPI.napi_create_function)(env, utf8name, length, cb, data, result)
}

#[inline]
pub unsafe fn napi_set_named_property(env: napi_env, object: napi_value, utf8name: *const c_char, value: napi_value) -> napi_status {
    (NAPI.napi_set_named_property)(env, object, utf8name, value)
}

#[inline]
pub unsafe fn napi_get_named_property(env: napi_env, object: napi_value, utf8name: *const c_char, result: *mut napi_value) -> napi_status {
    (NAPI.napi_get_named_property)(env, object, utf8name, result)
}

#[inline]
pub unsafe fn napi_typeof(env: napi_env, value: napi_value, result: *mut i32) -> napi_status {
    (NAPI.napi_typeof)(env, value, result)
}

#[inline]
pub unsafe fn napi_get_value_string_utf8(
    env: napi_env,
    value: napi_value,
    buf: *mut c_char,
    bufsize: usize,
    result: *mut usize,
) -> napi_status {
    (NAPI.napi_get_value_string_utf8)(env, value, buf, bufsize, result)
}

#[inline]
pub unsafe fn napi_create_string_utf8(env: napi_env, str: *const c_char, length: usize, result: *mut napi_value) -> napi_status {
    (NAPI.napi_create_string_utf8)(env, str, length, result)
}

#[inline]
pub unsafe fn napi_get_value_bool(env: napi_env, value: napi_value, result: *mut bool) -> napi_status {
    (NAPI.napi_get_value_bool)(env, value, result)
}

#[inline]
pub unsafe fn napi_get_value_double(env: napi_env, value: napi_value, result: *mut f64) -> napi_status {
    (NAPI.napi_get_value_double)(env, value, result)
}

#[inline]
pub unsafe fn napi_get_value_int64(env: napi_env, value: napi_value, result: *mut i64) -> napi_status {
    (NAPI.napi_get_value_int64)(env, value, result)
}

#[inline]
pub unsafe fn napi_create_double(env: napi_env, value: f64, result: *mut napi_value) -> napi_status {
    (NAPI.napi_create_double)(env, value, result)
}

#[inline]
pub unsafe fn napi_create_int64(env: napi_env, value: i64, result: *mut napi_value) -> napi_status {
    (NAPI.napi_create_int64)(env, value, result)
}

#[inline]
pub unsafe fn napi_get_boolean(env: napi_env, value: bool, result: *mut napi_value) -> napi_status {
    (NAPI.napi_get_boolean)(env, value, result)
}

#[inline]
pub unsafe fn napi_create_object(env: napi_env, result: *mut napi_value) -> napi_status {
    (NAPI.napi_create_object)(env, result)
}

#[inline]
pub unsafe fn napi_create_array_with_length(env: napi_env, length: usize, result: *mut napi_value) -> napi_status {
    (NAPI.napi_create_array_with_length)(env, length, result)
}

#[inline]
pub unsafe fn napi_set_element(env: napi_env, object: napi_value, index: u32, value: napi_value) -> napi_status {
    (NAPI.napi_set_element)(env, object, index, value)
}

#[inline]
pub unsafe fn napi_throw_error(env: napi_env, code: *const c_char, msg: *const c_char) -> napi_status {
    (NAPI.napi_throw_error)(env, code, msg)
}

#[inline]
pub unsafe fn napi_get_undefined(env: napi_env, result: *mut napi_value) -> napi_status {
    (NAPI.napi_get_undefined)(env, result)
}

#[inline]
pub unsafe fn napi_get_null(env: napi_env, result: *mut napi_value) -> napi_status {
    (NAPI.napi_get_null)(env, result)
}

#[inline]
pub unsafe fn napi_is_array(env: napi_env, value: napi_value, result: *mut bool) -> napi_status {
    (NAPI.napi_is_array)(env, value, result)
}

#[inline]
pub unsafe fn napi_get_element(env: napi_env, object: napi_value, index: u32, result: *mut napi_value) -> napi_status {
    (NAPI.napi_get_element)(env, object, index, result)
}

#[inline]
pub unsafe fn napi_get_property_names(env: napi_env, object: napi_value, result: *mut napi_value) -> napi_status {
    (NAPI.napi_get_property_names)(env, object, result)
}

#[inline]
pub unsafe fn napi_create_error(env: napi_env, code: napi_value, message: napi_value, result: *mut napi_value) -> napi_status {
    (NAPI.napi_create_error)(env, code, message, result)
}

#[inline]
pub unsafe fn napi_throw(env: napi_env, error: napi_value) -> napi_status {
    (NAPI.napi_throw)(env, error)
}

#[inline]
pub unsafe fn napi_create_promise(env: napi_env, deferred: *mut napi_deferred, promise: *mut napi_value) -> napi_status {
    (NAPI.napi_create_promise)(env, deferred, promise)
}

#[inline]
pub unsafe fn napi_resolve_deferred(env: napi_env, deferred: napi_deferred, value: napi_value) -> napi_status {
    (NAPI.napi_resolve_deferred)(env, deferred, value)
}

#[inline]
pub unsafe fn napi_reject_deferred(env: napi_env, deferred: napi_deferred, value: napi_value) -> napi_status {
    (NAPI.napi_reject_deferred)(env, deferred, value)
}

#[inline]
pub unsafe fn napi_create_async_work(
    env: napi_env,
    resource: napi_value,
    resource_name: napi_value,
    execute: napi_async_execute_callback,
    complete: napi_async_complete_callback,
    data: *mut c_void,
    work: *mut napi_async_work,
) -> napi_status {
    (NAPI.napi_create_async_work)(env, resource, resource_name, execute, complete, data, work)
}

#[inline]
pub unsafe fn napi_queue_async_work(env: napi_env, work: napi_async_work) -> napi_status {
    (NAPI.napi_queue_async_work)(env, work)
}

#[inline]
pub unsafe fn napi_delete_async_work(env: napi_env, work: napi_async_work) -> napi_status {
    (NAPI.napi_delete_async_work)(env, work)
}

#[inline]
pub unsafe fn napi_define_class(
    env: napi_env,
    name: *const c_char,
    length: usize,
    constructor: napi_callback,
    data: *mut c_void,
    properties: *const napi_property_descriptor,
    property_count: usize,
    result: *mut napi_value,
) -> napi_status {
    (NAPI.napi_define_class)(env, name, length, constructor, data, property_count, properties, result)
}

#[inline]
pub unsafe fn napi_wrap(
    env: napi_env,
    object: napi_value,
    native: *mut c_void,
    finalize: napi_finalize,
    hint: *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    (NAPI.napi_wrap)(env, object, native, finalize, hint, result)
}

#[inline]
pub unsafe fn napi_unwrap(env: napi_env, object: napi_value, result: *mut *mut c_void) -> napi_status {
    (NAPI.napi_unwrap)(env, object, result)
}

#[inline]
pub unsafe fn napi_get_new_target(env: napi_env, info: napi_callback_info, result: *mut napi_value) -> napi_status {
    (NAPI.napi_get_new_target)(env, info, result)
}

#[inline]
pub unsafe fn napi_create_bigint_int64(env: napi_env, value: i64, result: *mut napi_value) -> napi_status {
    (NAPI.napi_create_bigint_int64)(env, value, result)
}

#[inline]
pub unsafe fn napi_create_bigint_uint64(env: napi_env, value: u64, result: *mut napi_value) -> napi_status {
    (NAPI.napi_create_bigint_uint64)(env, value, result)
}

#[inline]
pub unsafe fn napi_get_value_bigint_int64(env: napi_env, value: napi_value, result: *mut i64, lossless: *mut bool) -> napi_status {
    (NAPI.napi_get_value_bigint_int64)(env, value, result, lossless)
}

#[inline]
pub unsafe fn napi_get_value_bigint_uint64(env: napi_env, value: napi_value, result: *mut u64, lossless: *mut bool) -> napi_status {
    (NAPI.napi_get_value_bigint_uint64)(env, value, result, lossless)
}

#[inline]
pub unsafe fn napi_is_typedarray(env: napi_env, value: napi_value, result: *mut bool) -> napi_status {
    (NAPI.napi_is_typedarray)(env, value, result)
}

#[inline]
pub unsafe fn napi_get_typedarray_info(
    env: napi_env,
    typedarray: napi_value,
    array_type: *mut i32,
    length: *mut usize,
    data: *mut *mut c_void,
    arraybuffer: *mut napi_value,
    byte_offset: *mut usize,
) -> napi_status {
    (NAPI.napi_get_typedarray_info)(env, typedarray, array_type, length, data, arraybuffer, byte_offset)
}

#[inline]
pub unsafe fn napi_create_arraybuffer(env: napi_env, byte_length: usize, data: *mut *mut c_void, result: *mut napi_value) -> napi_status {
    (NAPI.napi_create_arraybuffer)(env, byte_length, data, result)
}

#[inline]
pub unsafe fn napi_create_typedarray(
    env: napi_env,
    array_type: i32,
    length: usize,
    arraybuffer: napi_value,
    byte_offset: usize,
    result: *mut napi_value,
) -> napi_status {
    (NAPI.napi_create_typedarray)(env, array_type, length, arraybuffer, byte_offset, result)
}
