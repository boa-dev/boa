use std::any::{Any, TypeId};

use boa_gc::{Finalize, Trace, custom_trace};
use hashbrown::hash_map::HashMap;

use crate::object::NativeObject;

/// This represents a `ECMAScript` specification \[`HostDefined`\] field.
///
/// This allows storing types which are mapped by their [`TypeId`].
#[allow(missing_debug_implementations)]
pub struct HostDefined<T: ?Sized = dyn NativeObject> {
    // INVARIANT: All key-value pairs `(id, obj)` satisfy:
    //  `id == TypeId::of::<T>() && obj.is::<T>()`
    // for some type `T : NativeObject`.
    types: HashMap<TypeId, Box<T>>,
}

impl<T: ?Sized> Default for HostDefined<T> {
    fn default() -> Self {
        Self {
            types: HashMap::default(),
        }
    }
}

// SAFETY: All traceable values are marked here, making this implementation
// safe. Only the default `dyn NativeObject` instantiation is traced: the
// collector's `Box<T>` impl needs a sized `T`, and `HostDefined<dyn Any>`
// is scanned conservatively instead.
unsafe impl Trace for HostDefined<dyn NativeObject> {
    custom_trace!(this, mark, {
        for value in this.types.values() {
            mark(value);
        }
    });
}

impl<T: ?Sized> Finalize for HostDefined<T> {}

impl HostDefined<dyn Any> {
    /// Conservatively roots every stored value.
    ///
    /// Entries are `Box<dyn Any>`, and `dyn Any` is not [`Trace`], so a
    /// host-defined slot holding a `JsObject` cannot be traced precisely.
    /// Each box is a single allocation of known extent, so it is scanned
    /// word by word; see
    /// [`Tracer::visit_conservative`](boa_gc::Tracer::visit_conservative).
    pub(crate) fn trace_conservatively(&self, tracer: &mut boa_gc::Tracer<'_>) {
        for value in self.types.values() {
            let ptr = core::ptr::from_ref(&**value).cast::<u8>();
            let len = size_of_val(&**value);
            // SAFETY: a live, initialised box allocation.
            let bytes = unsafe { core::slice::from_raw_parts(ptr, len) };
            trace_bytes(bytes, tracer);
        }
    }

    /// Insert a type into the [`HostDefined`].
    #[track_caller]
    pub fn insert_default<T: Any + Default>(&mut self) -> Option<Box<T>> {
        self.types
            .insert(TypeId::of::<T>(), Box::<T>::default())
            .and_then(|t| t.downcast().ok())
    }

    /// Insert a type into the [`HostDefined`].
    #[track_caller]
    pub fn insert<T: Any>(&mut self, value: T) -> Option<Box<T>> {
        self.types
            .insert(TypeId::of::<T>(), Box::new(value))
            .and_then(|t| t.downcast().ok())
    }

    /// Remove type T from [`HostDefined`], if it exists.
    ///
    /// Returns [`Some`] with the object if it exits, [`None`] otherwise.
    #[track_caller]
    pub fn remove<T: Any>(&mut self) -> Option<Box<T>> {
        self.types
            .remove(&TypeId::of::<T>())
            .and_then(|t| t.downcast().ok())
    }

    /// Get type T from [`HostDefined`], if it exists.
    #[track_caller]
    pub fn get<T: Any>(&self) -> Option<&T> {
        self.types
            .get(&TypeId::of::<T>())
            .map(Box::as_ref)
            .and_then(<dyn Any>::downcast_ref::<T>)
    }

    /// Get type T from [`HostDefined`], if it exists.
    #[track_caller]
    pub fn get_mut<T: Any>(&mut self) -> Option<&mut T> {
        self.types
            .get_mut(&TypeId::of::<T>())
            .map(Box::as_mut)
            .and_then(<dyn Any>::downcast_mut::<T>)
    }

    /// Get a tuple of types from [`HostDefined`], returning `None` for the types that are not on the map.
    #[track_caller]
    pub fn get_many_mut<T, const SIZE: usize>(&mut self) -> T::NativeTupleMutRef<'_>
    where
        T: NativeTuple<SIZE>,
    {
        let ids = T::as_type_ids();
        let refs: [&TypeId; SIZE] = std::array::from_fn(|i| &ids[i]);
        let anys = self
            .types
            .get_disjoint_mut(refs)
            .map(|o| o.map(|v| &mut **v));

        T::mut_ref_from_anys(anys)
    }
}

impl HostDefined<dyn NativeObject> {
    /// Insert a type into the [`HostDefined`].
    #[track_caller]
    pub fn insert_default<T: NativeObject + Default>(&mut self) -> Option<Box<T>> {
        self.types
            .insert(TypeId::of::<T>(), Box::<T>::default())
            .and_then(|t| {
                // triggers downcast from NativeObject to Any
                let t: Box<dyn Any> = t;
                t.downcast().ok()
            })
    }

    /// Insert a type into the [`HostDefined`].
    #[track_caller]
    pub fn insert<T: NativeObject>(&mut self, value: T) -> Option<Box<T>> {
        self.types
            .insert(TypeId::of::<T>(), Box::new(value))
            .and_then(|t| {
                // triggers downcast from NativeObject to Any
                let t: Box<dyn Any> = t;
                t.downcast().ok()
            })
    }

    /// Remove type T from [`HostDefined`], if it exists.
    ///
    /// Returns [`Some`] with the object if it exits, [`None`] otherwise.
    #[track_caller]
    pub fn remove<T: NativeObject>(&mut self) -> Option<Box<T>> {
        self.types.remove(&TypeId::of::<T>()).and_then(|t| {
            // triggers downcast from NativeObject to Any
            let t: Box<dyn Any> = t;
            t.downcast().ok()
        })
    }

    /// Get type T from [`HostDefined`], if it exists.
    #[track_caller]
    pub fn get<T: NativeObject>(&self) -> Option<&T> {
        self.types
            .get(&TypeId::of::<T>())
            .map(Box::as_ref)
            .and_then(<dyn NativeObject>::downcast_ref::<T>)
    }

    /// Get type T from [`HostDefined`], if it exists.
    #[track_caller]
    pub fn get_mut<T: NativeObject>(&mut self) -> Option<&mut T> {
        self.types
            .get_mut(&TypeId::of::<T>())
            .map(Box::as_mut)
            .and_then(<dyn NativeObject>::downcast_mut::<T>)
    }

    /// Get a tuple of types from [`HostDefined`], returning `None` for the types that are not on the map.
    #[track_caller]
    pub fn get_many_mut<T, const SIZE: usize>(&mut self) -> T::NativeTupleMutRef<'_>
    where
        T: NativeTuple<SIZE>,
    {
        let ids = T::as_type_ids();
        let refs: [&TypeId; SIZE] = std::array::from_fn(|i| &ids[i]);
        let anys = self.types.get_disjoint_mut(refs).map(|o| {
            o.map(|v| {
                let v: &mut dyn Any = &mut **v;
                v
            })
        });

        T::mut_ref_from_anys(anys)
    }
}

impl<T: ?Sized> HostDefined<T> {
    /// Check if the [`HostDefined`] has type T.
    #[must_use]
    #[track_caller]
    pub fn has<U: 'static>(&self) -> bool {
        self.types.contains_key(&TypeId::of::<U>())
    }

    /// Clears all the objects.
    #[track_caller]
    pub fn clear(&mut self) {
        self.types.clear();
    }
}

/// This trait represents a tuple of [`NativeObject`]s capable of being
/// used in [`HostDefined`].
///
/// This allows accessing multiple types from [`HostDefined`] at once.
pub trait NativeTuple<const SIZE: usize> {
    type NativeTupleMutRef<'a>;

    fn as_type_ids() -> [TypeId; SIZE];

    fn mut_ref_from_anys(anys: [Option<&'_ mut dyn Any>; SIZE]) -> Self::NativeTupleMutRef<'_>;
}

macro_rules! impl_native_tuple {
    ($size:literal $(,$name:ident)* ) => {
        impl<$($name: Any,)*> NativeTuple<$size> for ($($name,)*) {
            type NativeTupleMutRef<'a> = ($(Option<&'a mut $name>,)*);

            fn as_type_ids() -> [TypeId; $size] {
                [$(TypeId::of::<$name>(),)*]
            }

            #[allow(unused_variables, unused_mut, clippy::unused_unit)]
            fn mut_ref_from_anys(
                anys: [Option<&'_ mut dyn Any>; $size],
            ) -> Self::NativeTupleMutRef<'_> {
                let mut anys = anys.into_iter();
                ($(
                    anys.next().flatten().and_then(|v| v.downcast_mut::<$name>()),
                )*)
            }
        }
    }
}

impl_native_tuple!(0);
impl_native_tuple!(1, A);
impl_native_tuple!(2, A, B);
impl_native_tuple!(3, A, B, C);
impl_native_tuple!(4, A, B, C, D);
impl_native_tuple!(5, A, B, C, D, E);
impl_native_tuple!(6, A, B, C, D, E, F);
impl_native_tuple!(7, A, B, C, D, E, F, G);
impl_native_tuple!(8, A, B, C, D, E, F, G, H);
impl_native_tuple!(9, A, B, C, D, E, F, G, H, I);
impl_native_tuple!(10, A, B, C, D, E, F, G, H, I, J);
impl_native_tuple!(11, A, B, C, D, E, F, G, H, I, J, K);
impl_native_tuple!(12, A, B, C, D, E, F, G, H, I, J, K, L);
/// Conservatively roots every GC pointer a byte range might hold.
///
/// Scans the range word by word, offering each word both raw and
/// with the NaN-box payload mask applied: a stored `JsValue` holds an
/// object as `tag | (addr & 0x0000_FFFF_FFFF_FFFF)`, so the raw word never
/// matches a live slot and the untagged form is the one that does.
fn trace_bytes(bytes: &[u8], tracer: &mut boa_gc::Tracer<'_>) {
    #[cfg(target_pointer_width = "64")]
    const NAN_BOX_PAYLOAD: usize = 0x0000_FFFF_FFFF_FFFF;
    // On 32-bit targets a NaN-boxed value keeps its tag in the other half, so
    // the pointer word is already the bare address.
    #[cfg(not(target_pointer_width = "64"))]
    const NAN_BOX_PAYLOAD: usize = usize::MAX;

    let base = bytes.as_ptr() as usize;
    let align = align_of::<usize>();
    let mut addr = base.next_multiple_of(align);
    let end = base + bytes.len();
    while addr + size_of::<usize>() <= end {
        // SAFETY: `addr` is in range and aligned for `usize`.
        let word = unsafe { core::ptr::read(addr as *const usize) };
        tracer.visit_conservative_word(word);
        tracer.visit_conservative_word(word & NAN_BOX_PAYLOAD);
        addr += size_of::<usize>();
    }
}
