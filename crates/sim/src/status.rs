//! What a side can do with a type of building or unit at the moment.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProductStatus {
    /// The side lacks a building that it needs for this.
    Locked,
    Available,
    /// The side can only begin when the building that it is constructing is ready.
    Busy,
    /// The unit waits behind others.
    Queued,
    InWork(Progress),
    /// The side cannot pay for the next step.
    OutOfCredits(Progress),
    /// The unit is finished, but there is no free cell beside its building.
    NoRoom,
    /// The building is finished and can be placed.
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub steps: u32,
    /// Number of steps that the whole work takes.
    pub total: u32,
}
