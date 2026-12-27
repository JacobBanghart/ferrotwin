# ferrotwin-background

Rust work while the app isn't open: sync, upload what's queued, clean a cache. The system runs it
at a time it chooses, under the conditions the job asks for (a network, a charger). If the app's
process isn't running, the system starts it for the run. Android: WorkManager. iOS:
BGTaskScheduler.

The promise: **at some point after `earliest_in_ms`, perhaps never on iOS. A short job gets about
30 seconds, a long one a few minutes.** Work the user waits for is `ferrotwin::task`'s job, and an
alert at a set time is ferrotwin-notifications'.

## Setting it up

```toml
# Cargo.toml
ferrotwin-background = "=0.6.1"
```

```toml
# ferrotwin.toml: every job's name (letters, digits, -, _, .). iOS needs each one in Info.plist,
# and schedule refuses a name that isn't here, on both platforms.
[background]
jobs = ["sync", "cleanup"]
```

On iOS each name becomes a `BGTaskSchedulerPermittedIdentifiers` entry, `<bundle id>.<name>`, and
`UIBackgroundModes` gets `fetch` and `processing`. On Android, WorkManager's manifest brings what it
needs: `RECEIVE_BOOT_COMPLETED`, `WAKE_LOCK` and its services. Nothing to ask the user for.

## The API

```rust
use ferrotwin_background::{BackgroundJob, BackgroundOutcome};

// In ferrotwin.toml's `start`, so it's set when the system starts the app for a run:
ferrotwin_background::on_run("sync", |run| {
    let outcome = match sync_now(&run) {
        Ok(()) => BackgroundOutcome::Done,
        Err(_) if run.expired() => BackgroundOutcome::Retry,
        Err(_) => BackgroundOutcome::Failed,
    };
    run.finish(outcome);
});

// From a screen, whenever: replaces the job of that name.
ferrotwin_background::schedule(BackgroundJob {
    needs_network: true,
    repeat_every_ms: Some(60 * 60_000),
    ..BackgroundJob::new("sync")
})?;
ferrotwin_background::cancel("sync");
```

- `BackgroundJob`: `name`; `earliest_in_ms`, not before this long from now; `needs_network` and
  `needs_charging`; `long`, a long job (iOS's processing task, minutes) or a short one (iOS's
  refresh task, about 30 s); `repeat_every_ms`, to run again that long after each run (at least
  15 minutes on Android). `BackgroundJob::new(name)` is a short one-off, as soon as allowed.
- `schedule` answers at once: `NotDeclared { name }` (not in `[background] jobs`), `TooMany` (iOS:
  one refresh and ten processing tasks pending per app), `Unavailable` (iOS: Background App Refresh
  off, the simulator; no platform installed), or `Failed { message }`.
- `on_run(name, handler)`: the work for the job. **The handler runs on a thread of its own, not
  the UI thread.** There may be no screen, and the work may block (a request, a database). It may
  update a screen's model if one exists in this process (`…Model::shared().update(…)`). A run that
  arrives before its handler is set waits for it, until its deadline: then it ends `Failed`.
- `BackgroundRun`: `name()`, `deadline_ms()` (when the stricter platform stops it, in ms since the
  epoch: 25 s after the start for a short job, 3 minutes for a long one), `expired()` (the platform
  asked it to stop: finish soon, with `Retry`), `finish(outcome)`. Dropping a run without finishing
  it finishes it `Failed`. Once a run has expired, the platform has already ended it (as a retry),
  and its `finish` changes nothing.
- `BackgroundOutcome`: `Done`; `Retry`, run again later (WorkManager's backoff, or on iOS in 15
  minutes at the earliest); `Failed`.

## What each platform guarantees

| | iOS short (`BGAppRefreshTask`) | iOS long (`BGProcessingTask`) | Android (WorkManager) |
|---|---|---|---|
| When it runs | when iOS decides, from how the user uses the app; `earliest_in_ms` is only a lower bound; **it may never run** | when the phone is idle, often overnight; can wait for power and a network | once its conditions hold and `earliest_in_ms` has passed; Doze and the standby bucket defer it, but it runs |
| Time per run | about 30 seconds | minutes, until iOS expires it | up to 10 minutes, then stopped and retried |
| At expiry | the task is completed for it, and tried again in 15 minutes at the earliest | the same | stopped, and retried with WorkManager's backoff |
| `needs_network`, `needs_charging` | not available: iOS decides | honoured | honoured |
| Repeats | the adapter submits the next run when one starts, and at the next launch if none is pending | the same | periodic work, at least 15 minutes apart |
| After a reboot | kept | kept | kept |
| After the user force-quits | nothing until the app is opened again | the same | a force stop cancels it until the next launch |
| The user's switch | Settings › Background App Refresh (per app, and global); Low Power Mode | the same | battery restrictions (the "Restricted" bucket) |
| Simulator, emulator | doesn't run (`schedule` answers `Unavailable`) | the same | runs |

## What survives what

- A job survives the app's process ending and the phone restarting, on both platforms.
- A force stop (Android) or a force quit (iOS) stops runs until the user opens the app again.
- Uninstalling removes the jobs.

## Store review

Nothing specific. App Review asks about `UIBackgroundModes` an app can't justify, so use the jobs
for something the user benefits from.

## Testing an app that uses it

Install a fake `BackgroundPlatform` and drive the runs yourself:

```rust
#[derive(Default)]
struct Phone {
    jobs: Mutex<Vec<BackgroundJob>>,
    finished: Mutex<Vec<(u64, BackgroundOutcome)>>,
}
impl BackgroundPlatform for Phone {
    fn submit(&self, job: BackgroundJob) -> Option<BackgroundError> {
        self.jobs.lock().unwrap().push(job);
        None
    }
    fn cancel(&self, _name: String) {}
    fn finished(&self, run_id: u64, outcome: BackgroundOutcome) {
        self.finished.lock().unwrap().push((run_id, outcome));
    }
}

ferrotwin_background::install_background_platform(phone.clone());
ferrotwin_background::background_started("sync".into(), 1, false); // the system starts a run
// …wait for phone.finished, as the handler runs on its own thread.
```

On an Android emulator, examples/capabilities/flows/background.sh schedules from the screen, ends
the process with a signal, and forces the runs through JobScheduler
(`adb shell cmd jobscheduler run -f [-n <namespace>] <package> <job id>`, with the id from
`adb shell dumpsys jobscheduler`). Don't end the process with `am kill`: Android records that as
the user's doing, WorkManager takes it for a force stop and reschedules everything when the
process next starts, and the forced run is dropped. A forced periodic job doesn't run before its
period is up either: WorkManager holds it.

A periodic job with no `earliest_in_ms` runs at once on Android, while the app is open.

On iOS, runs need a device: run from Xcode, pause, and in the debugger
`e -l objc -- (void)[[BGTaskScheduler sharedScheduler] _simulateLaunchForTaskWithIdentifier:@"<bundle id>.sync"]`
(and `_simulateExpirationForTaskWithIdentifier:` for the expiry path).
