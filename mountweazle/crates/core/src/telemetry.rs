// SPDX-License-Identifier: MIT
//! Serialized controller boundary. No formatting, blocking or direct I/O.
//! Each accepted operation or failure is observed once at the owning layer.
//! Pure validators, IRQ fragments, sector copies and readiness polls stay quiet.
use crate::{
    composite::{Composite, Drained, Idle, Reply},
    diagnostic_store::{self, Mount},
    events::{Event, Filter, Kind, Queue, Severity},
    flash_service::{Fault, State},
    journal_pools::{Archive, JournalFlash, JournalPools, Pool},
    persistence,
    retained::Retained,
    snapshot::StagedError,
    transport::{self, Transport},
};

const SECOND_US    : u64   = 1_000_000;
const MINUTE_US    : u64   = 60 * SECOND_US;
const RUNTIME_DEPTH: usize = 16;

#[derive(Default)]
struct Window {
    start_us  : u64,
    seen      : u32,
    suppressed: u32,
}

impl Window {
    fn admit(&mut self, kind: Kind, now_us: u64, duration_us: u64) -> bool {
        if now_us.saturating_sub(self.start_us) >= duration_us {
            self.start_us = now_us;
            self.seen     = 0;
        }

        let mask = kind.mask();

        if self.seen & mask != 0 {
            self.suppressed = self.suppressed.saturating_add(1);
            return false;
        }

        self.seen |= mask;
        true
    }
}

pub struct ControllerLog<
    const CRITICAL: usize,
    const ROUTINE : usize,
    const DEPTH   : usize,
    const PAGE    : usize,
> {
    pub pools            : JournalPools<CRITICAL, ROUTINE, DEPTH, PAGE>,
    pub runtime_filter   : Filter,
    pub persistent_filter: Filter,
    pub console          : crate::console::Console,
    pub runtime          : Queue<RUNTIME_DEPTH>,
        boot_id          : u32,
        sequence         : u32,
        now_us           : u64,
        live             : Window,
        durable          : Window,
        exhausted        : u32,
        journal_fault    : Option<Fault>,
}

impl<const CRITICAL: usize, const ROUTINE: usize, const DEPTH: usize, const PAGE: usize>
    ControllerLog<CRITICAL, ROUTINE, DEPTH, PAGE>
{
    pub fn new(boot_id: u32, pools: JournalPools<CRITICAL, ROUTINE, DEPTH, PAGE>) -> Self {
        Self {
            pools,
            boot_id,
            runtime_filter   : Filter::new(Severity::Info),
            persistent_filter: Filter::new(Severity::Warning),
            console          : Default::default(),
            runtime          : Queue::default(),
            sequence         : 0,
            now_us           : 0,
            live             : Window::default(),
            durable          : Window::default(),
            exhausted        : 0,
            journal_fault    : None,
        }
    }

    /// Sample the controller clock before dispatch. Never reopen windows on rollback.
    pub fn sample(&mut self, uptime_us: u64) -> bool {
        if uptime_us < self.now_us {
            return false;
        }

        self.now_us = uptime_us;
        true
    }

    /// Repeat suppression is separate from queue overflow and sequence exhaustion.
    pub fn suppressed(&self) -> (u32, u32, u32) {
        (
            self.live.suppressed,
            self.durable.suppressed,
            self.exhausted,
        )
    }

    pub fn emit(&mut self, kind: Kind) {
        self.emit_with_sense(kind, None);
    }

    fn emit_with_sense(&mut self, kind: Kind, sense: Option<crate::sense::Sense>) {
        // Stream independently. A verbose terminal must never consume
        // journal sequence numbers or change either history filter.
        self.console
            .observe(kind, self.now_us, &self.runtime_filter, sense);
        let critical = kind.severity() == Severity::Critical;
        let live     = self.runtime_filter.accepts(kind, false)
            && (critical || self.live.admit(kind, self.now_us, SECOND_US));
        let durable  = self.persistent_filter.accepts(kind, true)
            && (critical || self.durable.admit(kind, self.now_us, MINUTE_US));

        if !live && !durable {
            return;
        }

        let Some(sequence) = self.sequence.checked_add(1) else {
            self.exhausted = self.exhausted.saturating_add(1);
            return;
        };
        self.sequence = sequence;
        let event = Event {
            kind,
            boot_id: self.boot_id,
            sequence,
            uptime_us: self.now_us,
        };

        // Each queue accounts for its own rejected entries. Neither path retries here.
        if live {
            self.runtime.push(event);
        }

        if durable {
            self.pools.enqueue(event, &self.persistent_filter);
        }
    }

    pub fn configure(&mut self, owner: &mut Composite, max_lun: u8) -> bool {
        let accepted = owner.configure(max_lun);
        self.emit(if accepted {
            Kind::UsbConfigured
        } else {
            Kind::TransportFailure
        });
        accepted
    }

    pub fn command<'a>(
        &mut self,
        owner    : &Composite,
        transport: &mut Transport,
        wrapper  : &'a [u8],
    ) -> Result<crate::bot::Command<'a>, transport::Error> {
        let result = owner.command(transport, wrapper);
        self.emit(match result {
            Ok(_)                             => Kind::CommandAccepted,
            Err(transport::Error::Wrapper(_)) => Kind::InvalidWrapper,
            Err(_)                            => Kind::TransportFailure,
        });
        result
    }

    pub fn setup(&mut self, owner: &mut Composite, request: [u8; 8]) -> Reply {
        let reply = owner.setup(request);

        if owner
            .diagnostics()
            .is_some_and(|port| port.session_closed())
        {
            self.console.stop();
        }

        if reply == Reply::CancelStorage {
            self.emit(Kind::BotReset);
        }

        reply
    }

    pub fn drain(
        &mut self,
        owner    : &mut Composite,
        transport: &mut Transport,
        idle     : Idle,
    ) -> Option<Drained> {
        let done = owner.drain(transport, idle)?;

        self.record_drain(&done);
        Some(done)
    }

    /// Shared by the single and split adapters after hardware quiescence.
    /// End the CDC subscription on bus reset without losing journal history.
    pub fn record_drain(&mut self, done: &Drained) {
        if *done == Drained::Unconfigured {
            self.console.stop();
        }

        self.emit(Kind::DrainComplete);
    }

    pub fn mount(
        &mut self,
        volume: &mut crate::diagnostic_fat::Volume<'_>,
        banks : [&diagnostic_store::Bank; 2],
    ) -> Result<Mount, diagnostic_store::Error> {
        let result = diagnostic_store::recover_mount(volume, banks);
        self.emit(match result {
            Ok(Mount::Empty | Mount::Restored(_)) => Kind::DiagnosticRestored,
            Ok(Mount::RebuiltDirectory(_))        => Kind::DirectoryRebuilt,
            Ok(Mount::RebuiltAfterLoss) | Err(_)  => Kind::StagingLost,
        });
        result
    }

    /// Observe a complete submission once. Never copy settings text or IDs.
    pub fn validation(&mut self, result: Result<&crate::settings::Candidate<'_>, &StagedError>) {
        self.emit(match result {
            Ok(_)                      => Kind::SettingsValidated,
            Err(StagedError::Store(_)) => Kind::SettingsStoreFailed,
            Err(_)                     => Kind::SettingsRejected,
        });
    }

    /// Record the classification, never the CDB, LBA, settings or reply data.
    pub fn check_condition(&mut self, sense: crate::sense::Sense) {
        use crate::sense::Sense;

        let kind = if sense == Sense::PROTECTED {
            Kind::ProtectedWrite
        } else if sense == Sense::WRITE_ERROR {
            Kind::StagingWriteFailed
        } else if sense == Sense::ABORTED {
            Kind::TransferAborted
        } else {
            Kind::ScsiCheckCondition
        };

        self.emit_with_sense(kind, Some(sense));
    }

    pub fn archive(
        &mut self,
        retained : &Retained,
        flash    : &impl JournalFlash,
        workspace: &mut [u8; crate::retained::REPORT_BYTES],
    ) -> Result<Archive, persistence::Error> {
        let result = self.pools.archive_crash(retained, flash, workspace);

        match result {
            Ok(Archive::Verified)                 => self.emit(Kind::CrashArchived),
            Err(persistence::Error::InvalidCrash) => self.emit(Kind::RetainedInvalid),
            Err(persistence::Error::Busy) | Ok(_) => {}
            Err(_) => self.unavailable(self.pools.quarantined().unwrap_or(Fault::Readback)),
        }

        result
    }

    fn unavailable(&mut self, fault: Fault) {
        if self.journal_fault != Some(fault) {
            self.journal_fault = Some(fault);
            self.emit(Kind::JournalUnavailable);
        }
    }

    /// Count a retry only when the serviced pool actually consumed its retry budget.
    pub fn poll(
        &mut self,
        now_ticks   : u64,
        write_window: bool,
        backend     : &mut impl JournalFlash,
        scratch     : &mut [u8],
    ) -> Result<Option<(Pool, State)>, persistence::Error> {
        let remaining     = |pool| self.pools.service(pool).retries_left();
        let prior_retries = [remaining(Pool::Critical), remaining(Pool::Routine)];
        let result        = self.pools.poll(now_ticks, write_window, backend, scratch);

        if let Ok(Some((pool, State::Pending))) = result {
            let retries_before_poll = prior_retries[usize::from(pool == Pool::Routine)];

            if self.pools.service(pool).retries_left() < retries_before_poll {
                self.emit(Kind::JournalRetry);
            }
        }

        match result {
            Ok(Some((_, State::VolatileOnly(fault)))) => self.unavailable(fault),
            Err(_) => self.unavailable(self.pools.quarantined().unwrap_or(Fault::Readback)),
            _ => {}
        }

        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exhausted_history_never_wraps_or_replaces_pending_evidence() {
        let     pools = JournalPools::<2, 4, 4, 256>::new(core::num::NonZeroU32::MIN, 0).unwrap();
        let mut log   = ControllerLog::new(1, pools);
        log.sequence = u32::MAX - 1;
        log.emit(Kind::UsbControllerFault);
        log.emit(Kind::UsbControllerFault);
        assert_eq!(log.runtime.pop().unwrap().sequence, u32::MAX);
        assert!(log.runtime.pop().is_none());
        assert_eq!(log.suppressed(), (0, 0, 1));
        assert!(
            log.pools
                .service(Pool::Critical)
                .volatile_event(1)
                .is_none()
        );
    }
}
