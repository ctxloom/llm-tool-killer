# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (coded_diagnostic::build).

edit-locked = test-lock: { $path } is a reviewed red test (red commit { $commit }). Stop and ask the owner; do not edit it, and do not change it through the shell. Fixing its setup or a compile error also needs an unlock, which only the owner runs: { $program } unlock { $path }
record-protected = test-lock: { $path } is the lock record, written by `{ $program } lock` and `{ $program } unlock` only. Stop and ask the owner.
config-protected = test-lock: { $path } holds the rules that guard this project's locks. Stop and ask the owner.
unlock-refused = test-lock: `{ $program } unlock` removes a lock, which is the owner's to do, in their own terminal. Stop and ask the owner.
nothing-to-lock = name the test files to lock, or a commit whose test files to lock with --commit
no-project = no project to lock in: there is no .ltk directory at or above the working directory
outside-project = { $path } is outside the project, so no lock can hold it
no-such-file = { $path } is not a file, so there is nothing to lock
not-locked = { $path } is not locked
not-a-test-file = { $path } is not a test file a lock can hold: locks hold *.test.rs, tests/**, *.feature and Gherkin step files
inline-test-module = { $path } holds its tests inline, in a production file, which a lock would freeze with the code; move them to a *.test.rs file first
file-invalid = the lock file is not a lock record: { $detail }
drift-changed = locked test { $path } differs from the content its lock recorded
drift-missing = locked test { $path } is gone: it was moved, renamed or deleted
