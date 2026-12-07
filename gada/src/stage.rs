//! The [`Stage`] contract between code producers and the runtime.

/// An operation the worker performs for one chunk contributed by a
/// [`Stage`]. More variants (e.g. compile-only, module import) can be
/// added later; workers match exhaustively.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageOperation<'a> {
    /// Compile and run the code chunk.
    RunCode(&'a str),
    /// Update the whole `globalThis` state.
    UpdateGlobalAll,
    /// Replay the whole `globalThis` state.
    ReplayGlobalAll,
}

/// A unit of work the worker can compile and run.
///
/// A stage contributes one or more [`StageOperation`]s; the worker
/// performs them in order. Plain strings implement it automatically —
/// that is the default stage 0, so the runtime can be used without any
/// preprocessor crate.
///
/// The multi-stage preprocessor in the `gada-preprocessor` crate
/// implements it for its `stage1` / `stage2` / `stage3` analyses.
pub trait Stage {
    /// Returns the stage identifier (`0` for raw source strings).
    fn stage(&self) -> u8;

    // /// The load stage: hands the compiled code over to a worker for processing.
    // fn load<W: Worker + ?Sized>(&self, worker: &mut W);
    /// The operations this stage contributes; each operation is
    /// performed (compiled, and later run) separately.
    fn get_operations(&self) -> impl Iterator<Item = StageOperation<'_>>;
}

impl<T: AsRef<str>> Stage for T {
    /// Default implementation of the blanket impl: always returns 0.
    fn stage(&self) -> u8 {
        0
    }

    /// Evaluating a plain string is a three-step pipeline: update the
    /// whole `globalThis` state, run the code, then replay the state.
    fn get_operations(&self) -> impl Iterator<Item = StageOperation<'_>> {
        // `IntoIterator::into_iter` to get by-value iteration (array
        // method-call syntax yields references before edition 2021).
        IntoIterator::into_iter([
            StageOperation::UpdateGlobalAll,
            StageOperation::RunCode(self.as_ref()),
            StageOperation::ReplayGlobalAll,
        ])
    }
}
