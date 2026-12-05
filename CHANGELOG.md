# Changelog

All notable changes to Flowsta Vault are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [2.0.0-beta.1] - 2026-12-05

**A beta of Flowsta Vault 2.0, for testing.** It installs over 1.8.0 and
opens the same identities and data. This first beta is the new look and the
groundwork; Agreements and Teams come in later betas. To go back, install
1.8.0 over it: your identities and data stay.

### Highlights

- **A new look, in dark and light.** Every page and every request has been
  redrawn. Choose Dark, Light or Match system in Settings.
- **Home** replaces Overview and starts from what you came to do. Requests
  that need your answer are listed under "Waiting for you".
- **Signatures** is the new name for Sign It, with one list of what you
  have signed.
- **One request at a time.** When two apps ask at once, the second waits
  its turn and shows when you have answered the first. A request used to be
  able to replace the one on screen.

### Added


- With automatic updates switched off, Settings > Updates says when a newer
  Flowsta Vault is out. Nothing is downloaded until you switch them on or
  install it yourself.
- A light theme, and the choice between Dark, Light and Match system in
  Settings.
- Every identity has a seal: a small pattern drawn from its permanent ID,
  shown beside its name so you can tell identities apart at a glance. It
  helps the eye and proves nothing by itself.
- A program on this computer can ask you to sign a file and leave the
  request waiting for up to a day. It stays in "Waiting for you" through a
  lock, and only the identity it was sent to can answer it. Web pages
  cannot do this.
- The `flowsta` command-line tool can connect to this Vault to sign and
  check files and to sign release manifests. Every request it makes shows
  in the Vault under the name "Flowsta command line".
- Each device keeps the certificate that says it belongs to your identity,
  and a device you add with a code keeps the approval of the device that
  added it. Nothing uses them yet; later betas do.

### Changed


- The notice "Flowsta Vault X is available", with its link to the download
  page, is gone from Overview and from Settings. The Vault updates itself,
  and "Restart to update" is the one message about a new version.
- "Set this device up to sync" waits when the Vault happens to be
  restarting Holochain at that moment, and carries on by itself. It used
  to say the Vault was still starting and ask you to try again.
- Overview is now Home, and Sign It is now Signatures.
- Whether you have signatures left this period is decided inside the
  Vault before anything is published. It used to be checked by the page.
- A release or server manifest can carry more than one signature, and
  every Flowsta program that checks one now uses the same rule.
- Locking the Vault drops a sign-in from another device that nobody
  answered.

## [1.8.0] - 2026-11-21

**On 1.7.0 or earlier? Install this version yourself, once.** Download the
file for your system below and install it over your copy. Your identities
and data stay. From 1.8.0 on, the Vault updates itself.

### Highlights

- **The Vault keeps itself up to date.** A new version downloads in the
  background and installs when you restart the Vault or quit it. "Restart
  to update" appears at the top of the window when one is ready, and says
  what it is doing while it installs. Before anything installs, the Vault
  checks that Flowsta signed that exact release. Settings → Updates turns
  it off.
- **A locked Vault keeps passing your apps' backups between your
  devices.** With the Vault locked and still syncing, the backups your
  apps keep in it go on travelling to your other devices, and apps can
  still back up and read their own backups. "Lock and stop syncing" stops
  it.
- **Adding a device finishes when the device has your data.** When you
  restore an identity, the Vault asks whether it is on another device you
  still have. If it is, setup stays open until this device holds what
  your other devices hold, and the page says which device it is waiting
  for. If that device is off, "Continue without it" ends the wait;
  nothing is lost, and the rest arrives when the two are next on
  together.
- **Two devices set up from the same recovery phrase can now sync.** A
  device set up from your recovery phrase in an older Flowsta Vault
  shares one key with your other device, and each keeps its own copy of
  your private data. Overview now says so on such a device and offers
  "Set this device up to sync". Your data is kept, and the signatures you
  made on either device stay listed.
- **You see who is asking to connect.** The connect dialog leads with a
  website's address, or with the name a desktop app's maker registered
  with Flowsta, and says when the app is already connected from somewhere
  else. Each connected app carries its own connection, so the Vault knows
  which app a request is from.
- **The Vault starts with no network, and uses less memory.** Offline,
  everything on your computer works, and the Vault connects once the
  network is back. Holochain 0.7.1 holds on to memory until it restarts,
  so the Vault restarts it once after setting up an identity and again at
  a quiet moment whenever it passes 1 GB, at most every six hours.
- **Long histories reach your other devices.** The Vault now runs a
  Holochain 0.7.1 built from the official source with a small set of
  fixes (listed at github.com/WeAreFlowsta/holochain-build). With the
  official 0.7.1 a large amount of data could stop part way between two
  devices. Nothing changes in your data, and devices on either build
  keep syncing with each other.

### Devices

- Your devices find each other sooner: devices of one identity tell each
  other about themselves as soon as they meet on your private network.
- A device that is off no longer holds up one being added, and app
  backups come from any of your devices that holds them, not only from
  the device that made them.
- The setup card and the Devices page say what the device knows:
  connecting, "Finishing setup", "Setup not finished", or how many
  records are missing. A device that is off is no longer said to be
  receiving.
- After a restart, an update included, changes from your other devices
  arrive sooner: in our tests within two minutes, often within seconds.
- A locked Vault that is still syncing shows as on to your other devices.
- A device you remove is refused by your other devices from the moment
  they know, and gets no more of your apps' backups. Settings → Devices
  says "Removing…" until the removal has reached your identity's public
  record.

### Connections

- An app disconnects only itself: when you disconnect inside an app, the
  Vault removes that app's own connection and records it in Activity.
- Every signature an app asks for shows its own approval, a request made
  straight after connecting included.
- A program that asks to connect without saying where it is from is
  refused before any dialog.

### Sign It

- Your signatures move to the next version of the signing network. Each
  device copies the signatures it wrote, with their revocations and
  thumbnails, and each copy carries its original's proof. The new version
  checks that a revocation or a thumbnail change comes from the person
  who signed. The Vault reads both versions, so each signature shows
  once.

### Changed

- Unlocking your Vault no longer adds a record to your history. The Vault
  signs with your identity's own key and writes nothing at an unlock.
- Right after an unlock, your records, devices and backups wait for
  Holochain to finish starting, instead of failing for up to a minute.
- The previous Holochain version (0.6) stops as soon as nothing of your
  identity needs it: no device of yours still uses it, and everything on
  it has been copied across.
- The Vault keeps a compressed copy of each Holochain version it ships
  (about 30 MB each), so a later update can leave an older version out of
  the download while your computer keeps running it.
- When Holochain keeps stopping, the Vault paces itself: after three
  restarts within ten minutes it waits a few minutes, and the sidebar
  says so. If Holochain stops answering while it is still running, the
  Vault restarts it after three minutes.
- The Vault's notices appear in one stack at the bottom right.

### Fixed

- macOS: after a crash or a forced quit, the parts that sync and hold
  your keys end with the Vault. They kept running until the next launch.
- Windows: after an update the Vault is back on its usual port, so apps
  find it without a restart of the computer.
- Windows: when the Vault quits or installs an update, its background
  services are asked to shut down and given time to finish.
- Linux: the Vault no longer crashes on computers with NVIDIA graphics
  when you move between pages, and quitting no longer brings up the
  desktop's crash report dialog.
- Linux packages depend on `xdg-utils`, which opening links from other
  apps needs.
- Signing in the first minute after unlocking waits for Holochain to
  finish starting, instead of failing with "The signature was not
  published".
- A signature whose thumbnail was changed twice shows the newest.
- After a restore made while Flowsta could not be reached, the notice
  says what happens: any username, display name and picture on your
  Flowsta account come back when Flowsta is reachable, and the Vault
  tries again by itself after a few minutes.
- Removing an identity and restoring one in the same session no longer
  leaves the new one unable to start.
- Locking the Vault, erasing it, or removing an identity while Holochain
  is still starting stops that start first.
- Changing your password several times within a few minutes no longer
  leaves Holochain stopped.
- Overview's plan card says it is checking your plan while the Vault is
  waiting for the answer, not "unavailable offline".

### Security

- An update is checked twice before it installs: the updater's own
  signature on the file, and Flowsta's signed list naming the version and
  every file's fingerprint.
- Every Holochain program in the download is checked against its
  published SHA-256 fingerprint when the release is built, and each
  release records those fingerprints as they ship.
- The Vault answers only requests addressed to this computer
  (`127.0.0.1` or `localhost`).
- Which identity the Vault holds is told only to Flowsta's own sites, to
  sites and apps you have connected, and to programs on your computer.

### For developers

- **The parts that run Holochain are a library.** What starts, watches,
  restarts and updates Holochain in the Vault now comes from
  [`flowsta-hc-lines`](https://github.com/WeAreFlowsta/flowsta-hc-lines),
  open source, for any Holochain desktop app.
- **Signed releases for your own app.** The Vault signs the list of a
  release's files as your Flowsta identity ("Publish a release"), after
  showing you every file, and
  [`flowsta-update-check`](https://github.com/WeAreFlowsta/flowsta-update-check)
  checks that signature in your app before an update installs. A manifest
  can name further downloads (an engine, a helper program), and an app
  that does not run Holochain can sign too.
- **A Rust client for the Vault.**
  [`flowsta-vault-client`](https://github.com/WeAreFlowsta/flowsta-rust-sdk)
  0.2 does from Rust what `@flowsta/holochain` does from a page.
- **List where your app connects from**, at dev.flowsta.com. The Vault
  takes a connection request for your app only from those addresses.
- **Each install gets a private token when it connects** and presents it
  on later calls. `@flowsta/holochain` 3.11.0 and `flowsta-vault-client`
  0.2 do this themselves; apps on older versions keep working as before.
- `POST /sign` asks the person every time. A release or node manifest
  request that nobody answers returns `408 timeout`.

## [1.8.0-rc.2] - 2026-11-20

Release candidate. Two changes for developers who sign their own apps'
releases in the Vault; nothing else differs from 1.8.0-rc.1.

### For developers

- **An app that does not run Holochain can sign its releases.** A release
  manifest had to carry a `holochain` block. It is now optional, and the
  signing dialog leaves the Holochain row out when there is none.
- **A release or node manifest request that nobody answers is a timeout.**
  It was answered `403 user_denied`, the same as a refusal. It is now
  `408 timeout`, as on every other request that waits for you.

## [1.8.0-rc.1] - 2026-11-20

Release candidate. It carries the changes of 1.8.0-beta10 under a version
number that installed betas update to.

### Devices

- **A device that is off no longer holds up one being added.** A new
  device asked the device that made each app backup for its copy and
  waited on every one, so with that device off it did not tell your
  other devices about itself and its setup stayed open. It now moves on
  after the first unanswered ask and tries again later.
- **App backups come from any of your devices that holds them.** A
  backup was fetched only from the device that made it. A device that
  is on and holds a copy now passes it on, so a new device gets the
  backups of one that is off or gone.
- **The setup card says what the device knows.** In the first minutes
  after a start it says it is connecting. When this device holds what
  your other devices hold it says "Your private data is here. Finishing
  setup on this device." The Devices page says "Finishing setup",
  "Setup not finished" or how many records are missing, and no longer
  says a device that is off is receiving.
- **Setup on a new device finishes sooner.** A new identity's apps now
  join their networks once, after the restart that follows their
  install.
- **After a restart, changes from your other devices arrive sooner.**
  A change made on another device could take several minutes to show on
  a device that had just restarted, an update included. In our tests it
  now arrives within two minutes, often within seconds.

### Fixed

- **macOS: after a crash or a forced quit, syncing stops with the
  Vault.** The parts that sync and hold your keys kept running until
  the next launch. They now end when the Vault does.
- Removing an identity and restoring one in the same session could
  leave the new one unable to start until the Vault was quit. Removal
  now finishes cleanly.

### Publishing

- Signing a release: "Sign and publish" turns on once the whole list
  of files has been scrolled into view.

## [1.8.0-beta10] - 2026-11-19

Not offered to installed Vaults: the updater compares "beta10" and
"beta9" as text and read it as older. Its changes are in 1.8.0-rc.1.

## [1.8.0-beta9] - 2026-11-19

### Devices

- **Adding a device finishes when the device has what your others hold,
  not after a set time.** When you restore an identity, the Vault asks
  whether it is on another device you still have. If it is, setup stays
  open until this device holds what the devices it has heard from hold,
  and the page says which device it is waiting for. If that device is
  off, "Continue without it" ends the wait; nothing is lost, and the rest
  arrives when the two are next on together.
- **Your devices find each other sooner.** A device restored from the
  recovery phrase could wait many minutes before it knew of your other
  devices. Devices of one identity now tell each other about themselves
  as soon as they meet on your private network.
- A locked Vault that is still syncing shows as on to your other devices.
- The Devices page and its count no longer say "Checking devices" on a
  new identity with one device.

### Fixed

- After a restore made while Flowsta could not be reached, the notice
  said your username and email would reconnect. It now says what happens:
  any username, display name and picture on your Flowsta account come
  back when Flowsta is reachable. The Vault also tries again by itself
  after a few minutes instead of waiting for the next start.

## [1.8.0-beta8] - 2026-11-18

### Connections

- A program that asks to connect without saying where it is from is
  refused before any dialog, and is told how to send its address. A
  connection made that way could not be used afterwards, and the app could
  not remove it.

### Signing a release

- A release manifest can name further downloads the release needs beside
  the app itself (an optional engine, a helper program). The signing dialog
  lists each one with its version, size and hash, like the files, and a
  manifest whose list is malformed is refused.

### Fixed

- Windows: the update's installer waits for the program file to be free
  before it writes it. It could stop at "Error opening file for writing".
- Linux: quitting no longer brings up the desktop's crash report dialog.
  The page's own process could fail in its clean-up a second after a
  clean quit; the Vault now ends it as the quit begins.

## [1.8.0-beta7] - 2026-11-17

### Connections

- **An app carries its own connection.** When you connect an app, the Vault
  hands that install a private token, and the app presents it on every
  later call. The Vault then knows which app a call is from, whatever else
  on the computer presents the same address. Apps built with
  `@flowsta/holochain` 3.11.0 or `flowsta-vault-client` 0.2 do this
  themselves; apps on older versions keep working as before.
- **The connect dialog names who is asking.** For a website it leads with
  the website's address ("example.org wants to connect as ..."); for a
  desktop app, with the name its maker registered with Flowsta. When the
  app is already connected from somewhere else, the dialog says so, and
  allowing it adds a connection without moving the existing one.
- **Developers list where their app connects from**, at dev.flowsta.com.
  The Vault takes a connection request for that app only from those
  addresses, and the dialog says when an address is not one the app's maker
  has listed.
- **An app disconnects only itself.** When you disconnect inside an app, the
  Vault removes that app's own connection, tells the app whether it did,
  and records it in Activity.
- **Every signature an app asks for shows its own approval**, a request made
  straight after connecting included.

### Devices

- A device that was given a key of its own with "Set this device up to
  sync" keeps its earlier copy of your records for 30 days after the last
  of them has been written under the new key, and removes that copy then.
  Your records themselves stay.

### Fixed

- Overview's plan card says it is checking your plan while the Vault is
  online and waiting for the answer. It said "unavailable offline" then
  too.

### Hardening

- The Vault answers only requests addressed to this computer (`127.0.0.1`
  or `localhost`).
- Which identity the Vault holds is told only to Flowsta's own sites, to
  sites and apps you have connected, and to programs on your computer.
- A request that says which identity it expects is answered about that
  identity only after you have approved the request.

## [1.8.0-beta6] - 2026-11-15

### Highlights

- **A locked Vault keeps passing your apps' backups between your
  devices.** With the Vault locked and still syncing, the backups your
  apps keep in it go on travelling to your other devices and arriving
  from them, and apps can still back up and read their own backups.
  Nobody is asked to unlock. "Lock and stop syncing" stops it. Each
  device needs this version: a device on an older Vault gets a locked
  Vault's new backups once that Vault is next unlocked.
- **Two devices set up from the same recovery phrase can now sync.** A
  device set up from your recovery phrase in an older Flowsta Vault shares
  one key with your other device, and each keeps its own copy of your
  private data. Overview now says so on such a device and
  offers "Set this device up to sync": the device gets a key of its own,
  your other device asks for the same step, and from then on the two
  share everything. Your data is kept, and the signatures you made on
  either device stay listed.
- **Long histories reach your other devices.** The Vault now runs a
  Holochain 0.7.1 built from the official source with a small set of
  fixes (listed at github.com/WeAreFlowsta/holochain-build). With the
  official 0.7.1 a large amount of data could stop part way between two
  devices, and anything older than about half an hour did not cross.
  Nothing changes in your data, and devices on either build keep syncing
  with each other.

### Changed

- **Unlocking your Vault no longer adds a record to your history.** Every
  unlock wrote one small permission record for each part of your data,
  which then had to sync to your other devices. Flowsta Vault now signs
  with your identity's own key and writes nothing at an unlock.
- Windows: when the Vault quits or installs an update, its background
  services are asked to shut down and given time to finish before they
  are ended.
- A device you remove is refused by your other devices from the moment
  they know, and gets no more of your apps' backups, also while it is
  locked. Settings > Devices says "Removing…" until the removal has
  reached your identity's public record.

### Fixed

- **Windows: after an update the Vault is back on its usual port.** The
  old Vault could stay behind without answering, so the new one started
  on another port and apps could not find it until a restart of the
  computer. A Vault left behind is now ended when the new one starts.
- The log no longer fills with warnings while your signatures are read
  for the first time after a start; it says once a minute that it is
  waiting.
- Linux packages depend on `xdg-utils`, which opening links from other
  apps needs.
- After "Restart to update" the Vault's window opens on its own. Before, a
  Vault that started when you logged in came back hidden after the update
  restarted it, and you had to open it from the Dock, the taskbar or the
  tray.

## [1.8.0-beta5] - 2026-11-06

The fifth beta of 1.8.0, the release candidate: three fixes found while beta
4 updated itself on Linux, macOS and Windows.

### Fixed
- Installing an update keeps the Vault's background programs stopped until
  the new version starts. Before, a signatures check that landed while they
  were stopping could start them again during the install.
- Sign It keeps showing the signatures your other devices made when the
  Vault starts or restarts its background programs. Before, if it asked for
  them before this identity's list of devices could be read, it took the
  identity to be on this device alone and did not ask again until something
  changed.
- Moving signatures to Sign It's new version: a copy that did not finish
  because the network answered too slowly is tried again in the next round
  and logged as waiting for it, not as failed, and a signature's revocations
  and thumbnail wait with it. Writing moves to the new version once nothing
  failed and nothing is waiting.

## [1.8.0-beta4] - 2026-11-06

The fourth beta of 1.8.0: installing an update is smoother, and your Sign
It signatures move to the next version of their network.

### Highlights
- **Restart to update shows what it is doing.** The button turns into
  "Installing…" and a panel says what comes next, and the window keeps
  responding the whole time. On Linux your computer asks for your
  password before anything closes: if you cancel, the Vault carries on as
  it was and offers the update again.
- **Sign It's next version.** Each device copies the signatures it wrote
  (with their revocations and thumbnails) to version 1.6 of the signing
  network, each copy carrying its original's proof, and once nothing is
  left to copy it signs there. Version 1.6 checks that a revocation or a
  thumbnail change comes from the person who signed. The Vault reads both
  versions, so each signature shows once.

### Changed
- The Restart to update button's hover text says what happens: the Vault
  installs the new version, then closes and opens again.
- The Vault's messages (the update panel, "Updated to" and the other
  notices) appear in one stack at the bottom right, on solid panels, so
  none of them covers the sidebar.

### Fixed
- An update that could not be installed, or whose password prompt was
  cancelled, is offered again. Before, it was not offered again until the
  next version.
- On Windows and macOS, an install that fails opens the Vault again
  instead of leaving it closed.
- Sign It reads a signature's revocations, thumbnail and history from
  their authors' own records, and the move to the new network carries only
  a signature's own revocations and thumbnail.
- Linked apps are read from the links that name this identity, revoked
  only by one of their own two agents.
- A device being added has the email and name from your other devices by
  the time its "on its way" card leaves. Before, they could follow a
  minute later.
- A signature whose thumbnail was changed twice could show the earlier
  thumbnail. Each change now follows the one before, and Sign It shows
  the newest.

## [1.8.0-beta3] - 2026-11-05

The third beta of 1.8.0, and the first to arrive through the updater. It
fixes what the second beta's logs showed on Windows and macOS.

### Highlights
- **The first beta that arrives by itself.** A Vault on 1.8.0-beta2
  downloads this one in the background and installs it when you restart
  the Vault or quit it.
- **Your identity is ready when the Vault says so.** Right after an
  unlock, your records, devices and backups wait for each part of your
  identity in Holochain to finish starting, instead of failing for up to
  a minute and catching up on the next round.

### Changed
- When the Vault stops the older Holochain version (0.6) because nothing
  of your identity needs it any more, it first lets what it is reading
  there finish.
- The Vault keeps a copy of each Holochain version it ships, also once
  your identities no longer need the older one, so a later Vault can
  still run it.
- The log says why the Vault starts or stops the older Holochain version,
  and what each update check found.
- On macOS and Linux the Vault asks Holochain to shut down, and Holochain
  stops its work at once, but this Holochain version keeps its network
  running afterward, so the Vault ends it after five seconds. The log now
  says so, instead of a warning that it did not stop.

### Fixed
- Locking the Vault, erasing it, or removing an identity while Holochain
  is still starting stops that start, and an erase or removal waits for
  it to stop before removing your files.
- A device you add finishes setting up about a minute after the other
  devices' profile arrives, instead of up to five minutes later.
- When two Vaults on one computer (another account's, or a test copy
  beside yours) start Holochain at the same moment, each connects to its
  own. Before, one of them could run without the newer Holochain version
  until it restarted.

## [1.8.0-beta2] - 2026-11-03

The second beta of 1.8.0. The Vault now keeps itself up to date, starts
with no network, and keeps Holochain's memory in check.

### Highlights
- **The Vault keeps itself up to date.** A new version downloads in the
  background and installs when you restart the Vault or quit it; "Restart
  to update" appears at the top of the window when one is ready. Before
  anything installs, the Vault checks that Flowsta signed that exact
  release. Settings → Updates turns it off. This beta is installed by
  hand; the next one arrives on its own.
- **The Vault starts with no network.** Offline, Holochain now starts and
  everything on your computer works, and the Vault connects once the
  network is back. Before, Holochain could not start at all without a
  network connection.
- **Less memory.** Holochain 0.7.1 holds on to memory it has used until it
  restarts. The Vault now restarts it once after setting up an identity
  (about 2 GB down to about 1.2 GB), and again at a quiet moment whenever
  it passes 1 GB, at most every six hours.

### Changed
- Your records right after the Vault starts wait for Holochain to be
  ready, instead of showing as not loaded for up to a minute on a slow
  start.
- A device added again with your recovery phrase starts the previous
  Holochain version only once its records have arrived, which brings them
  in faster. Beside a device still on 1.6.1 this takes up to five minutes
  longer.
- If Holochain stops answering while it is still running, the Vault
  restarts it after three minutes.
- On macOS and Linux, quitting the Vault now asks Holochain to shut down
  the way it expects. Before, it was ended at once (the 1.8.0-beta1 notes
  said otherwise). Windows still ends it at once.

### Added
- "Publish a release": the Vault can sign the list of a release's files
  for Flowsta's release tool, after showing you every one.

### Fixed
- Changing your password several times within a few minutes no longer
  leaves Holochain stopped. Restarts the Vault makes itself (after a
  password change, an upgrade, for memory, or when the network comes
  back) no longer count as Holochain stopping on its own. In 1.8.0-beta1
  the fourth change within ten minutes was undone, and Holochain stayed
  stopped for up to ten minutes.

### Security
- Each release records the fingerprints of its Holochain programs as
  they ship, after code signing, so a later release can check the copies
  it restores.
- An update is checked twice before it installs: the updater's own
  signature on the file, and Flowsta's signed list naming the version and
  every file's fingerprint.

## [1.8.0-beta1] - 2026-11-02

The first beta of 1.8.0. Most of it is under the hood: the parts of the
Vault that start, watch and update Holochain now come from
`flowsta-hc-lines`, an open-source component other Holochain apps can use
too.

### Highlights
- **When Holochain keeps stopping, the Vault paces itself.** After three
  restarts within ten minutes it waits a few minutes before trying again,
  and the sidebar says so: "Holochain keeps stopping. The Vault tries
  again in a few minutes. Restarting the Vault may also help."
- **A copy of each Holochain version, kept on your computer.** The Vault
  keeps a compressed copy of each Holochain version it uses (about 30 MB
  each) in its own folder, and removes a version nothing on your computer
  needs any more. A later update can then leave an older version out of
  the download while your computer keeps running it, offline too.
- **The previous Holochain version steps aside as soon as nothing needs
  it.** After the move to Holochain 0.7.1 it keeps running only while one
  of your devices still uses it or your data is not yet all copied
  across, and it now stops without waiting for the Vault to restart.

### Changed
- The previous Holochain version stays until the Vault has recorded a
  complete copy of everything on it.
- New records go to the previous Holochain version as well only while one
  of your devices still reads them there.
- An identity restored from its recovery phrase that hears from no device
  on the previous Holochain version stops listening there after 14 days
  and 30 rounds in which it could reach the network.
- Quitting the Vault asks Holochain and the key store to shut down before
  closing them.
- Retries after a Holochain error depend on the kind of error, not its
  wording, so they hold across Holochain versions.

### Fixed
- On Linux computers with NVIDIA graphics, the Vault no longer crashes
  when you move between pages.
- A record Holochain returns in a form the Vault cannot read back is left
  out, instead of being kept with its details empty.
- Signing in the first minute after unlocking waits for Holochain to
  finish starting, instead of failing with "The signature was not
  published".

### Security
- Every Holochain program in the download is checked against its
  published SHA-256 fingerprint when the release is built, and a mismatch
  stops the build.
- The Windows code-signing tool is checked against its SHA-256
  fingerprint before it signs anything.

## [1.7.0] - 2026-10-29

### Highlights
- **Your Vault now runs on Holochain 0.7.1.** Holochain is the technology
  that keeps your identity and data on your own devices instead of on a
  company's servers. The first time you unlock after updating, your Vault
  copies your data to the new version by itself. Nothing is deleted, and
  there is nothing for you to do.
- **Update your devices whenever suits you.** If you use your Vault on more
  than one computer, they don't need to update on the same day. A computer
  still on the previous version keeps working and stays in step with the
  updated ones.
- **Anything new starts on the new version.** An identity you create,
  restore from your recovery phrase, or add to another computer after
  updating uses the new version from the start.
- **Your devices can check they still belong to you, without asking us.**
  Each of your computers can confirm on its own that it is still one of
  yours, and a computer you remove from your identity stops acting for it
  as soon as it finds out.
- **Security updates.** Your Vault's privacy protections go further still.
  Websites you haven't signed in to now see only that a Vault is installed,
  not which identity it holds. A private lookup code no longer travels in
  web addresses, where it could end up in logs. And the parts of the Vault
  that check websites' security certificates are on their latest patched
  versions.

### Added
- Rename this device in Settings → Devices; your other devices and the
  apps that list them see the new name within a minute.
- Settings → Devices shows the move while it runs ("Moving your records
  … N of M"), and Activity says once per device when your Vault synced
  to the new network.
- Flowsta's dashboard can set your picture back to the Vault's own default
  face on every device.
- The Vault can sign Flowsta's server manifests for a linked release tool,
  showing exactly what it signs and only on your approval.

### Changed
- The Vault is ready as soon as its first Holochain network is, and the
  second follows in the background; apps no longer wait for both.
- "Your private data is on its way" shows only while there is another
  device to wait for, names it, and leaves as soon as setup has finished.
  A device added to an identity now learns its email from the first
  device.

### Fixed
- Two devices of a large identity kept in step: the Vault now limits how
  much one sync exchange carries, after Holochain 0.7.1 dropped larger
  exchanges and such devices stopped syncing.
- A device restored from its phrase gets its things within a minute or
  two, not after five.
- Signatures and their amendments are listed once each on every device,
  and the Overview counts them once.
- The Backups card no longer shows a smaller number for a moment when the
  Overview opens, and a backup an app deletes leaves your other devices as
  quickly as a new one arrives.
- Opening a second copy of the Vault brings the running one to the front
  instead of starting beside it (on Windows, copies could stack up).
- Fetching app backups from another device no longer waits minutes for a
  device that is closed or asleep.
- Signing in with a computer clock that is off now retries once with the
  server's time.
- On macOS, two key stores under one identity no longer collide on a fresh
  install.
- A device's id is created once on a fresh install, so it registers with
  your account straight away.
- Removing an identity leaves one the next launch can find, instead of
  showing the setup wizard.

## [1.7.0-beta17] - 2026-10-29

What Eric's beta16 hand pass found.

### Fixed
- The Overview's Backups card showed a smaller number for a moment each
  time the page opened, then the full one: the backups made on this device
  and the copies kept of the other devices' load separately, and the card
  showed the first part on its own. It now waits for both.
- A backup an app deleted was removed from the other devices only on the
  next sync pass, up to a minute later. A deletion now reaches them as
  quickly as a new backup does.

### Tests
- The devices legs check that a backup deleted on one device is dropped on
  the other.

## [1.7.0-beta16] - 2026-10-28

What Eric's beta15 hand pass found (the Mac ten backups short of Linux
for days, on an identity of about 2,300 records).

### Fixed
- Two devices of a large identity could stop syncing for good after the
  move to the new network: records written on one never reached the
  other. Holochain 0.7.1 checks which of the offered data it already holds
  in one database query that names every item three times, and the
  database refuses a query naming more than about 11,000 items, so a
  device dropped every exchange that offered more. Each device's move
  writes thousands of records at once, so every exchange between the two
  was that large, and while they never finished one, neither would accept
  the other's direct deliveries either. The Vault now tells its conductor
  to take at most 1 MiB of data per exchange, a few thousand items; a
  larger backlog arrives over several exchanges. Both devices need this
  version.

### Tests
- A two-device move leg: two 1.6.1 devices of a 2,500-record identity
  update together, move, and restart with the old network retired; a
  record written on each must reach the other, and neither conductor may
  drop an exchange.

## [1.7.0-beta15] - 2026-10-28

What the beta14 harness legs found.

### Fixed
- A device restored from its phrase could wait five minutes before
  anything arrived: its first ask of the network for the other devices'
  records hung for the client's whole request timeout on the cold cell, and
  the hand-off that tells it where its other devices are waited behind
  that ask. The ask now gives up after a minute and the round moves on; it
  asks again on the next round, when the cell is warmer.

## [1.7.0-beta14] - 2026-10-28

What Eric's beta13 hand pass found.

### Fixed
- An identity on several devices listed each of its web-era signatures
  once per device, and the Overview counted them all: every device carries
  the same records to the new line itself, so a three-device identity held
  three witnessed copies of each original. One row per original now, on
  the Vault's list and on the page's combination of own and linked rows,
  with an amendment pointed at the copy that stays; a list cached before
  this fix collapses the same way on the next unlock.

## [1.7.0-beta13] - 2026-10-28

What the beta12 restore of an identity born in the Vault found (Billz,
restored on a second device).

### Fixed
- A device that joined an identity whose first device had never written a
  profile record kept the "Your private data is on its way" card up for
  good after setup had finished, its spinner turning and its "Waiting for
  <device>, online a moment ago..." line frozen as if the other device were
  offline. The card now leaves exactly when setup finishes, and the line
  reads "<device> is online. Your things are on their way..." while it
  shows.
- The first device now writes the identity's profile record (email,
  username, display name) when none exists, the way it already wrote the
  picture, so a device added later learns the email from it. Until now only
  a username claim or an email change wrote that record, and adding the
  email on a device without one wrote nothing. A joined device that still
  has no email once setup is done is asked for it, as a single-device
  restore always was.
- The Signatures card said "Syncing from the network" beside a 0 for half
  an hour after a restore. It now says none have been found yet while the
  network is still answering.
- The per-device lines on that card read every other device as heard a
  moment ago, however long ago it was last seen: the list index was being
  passed where the current time belonged.
- Beside a device still on 1.6.1, a device on 1.7.0 could read as still
  receiving records for good, so its "on its way" card never left: it
  counted its records on the new line, where each record is one version,
  while the 1.6.1 device counts every version it holds on the old line.
  The device now counts what it holds on its attached 0.6 line too. Found
  by the new harness assertion on the phrase-restore path.

### Tests
- The rules for the setup card and the email callout live in one tested
  module (`npm run test:unit`); the devices harness leg asserts the joining
  device reads as being set up from the moment it joins and stops once its
  round has everything, on the code path and on the phrase-restore path;
  a UI spec watches the joining device's own window: the card from the
  first moment, honest lines while it waits, gone when the device has
  everything, no question about the email.

## [1.7.0-beta12] - 2026-10-27

What the beta11 harness legs found.

### Fixed
- On a fresh install the device's id could be minted twice at once (the
  registration, the devices round and the backup lane all ask for it in
  the same second), so one of them saw no id and the device registered
  with the account a minute late, and the id a caller got could differ
  from the one kept on disk. One minting at a time now.

## [1.7.0-beta11] - 2026-10-27

The two Overview findings from the beta10 phrase-restore leg.

### Fixed
- A device that joined an identity kept its "Your private data is on its
  way" card up for ten minutes after both bars were full, when the identity
  has no profile record to wait for. The other device's record says how
  many records it holds, its profile record included, so matched counts
  end the wait on the next round.
- A phrase restore showed an unstyled line calling the device the
  identity's only one, in the seconds before the new network's cell had
  heard from anyone. The line is gone. The card keeps waiting, and after
  ten quiet minutes says that no other device has answered yet, with the
  import door, without claiming to know there is none.

## [1.7.0-beta10] - 2026-10-27

What the automated legs found on beta9.

### Fixed
- An identity restored by phrase on 1.7.0 lost its connection to the new
  network a minute after it came up, until the app was closed. Its devices
  round attached the old network's line to look for older records, and
  that start made a fresh connection origin the running new-network
  conductor did not accept. The attached line keeps the origin in force.
- A device on 1.7.0 with another device still on 1.6.1 was not listed by
  that device, and the 1.6.1 device's app backups never reached it. Its
  device record now goes to the old network's line every round while that
  line runs, and the backup lane listens on a line that comes up later.
- Closing the Vault within a minute of the move made the next start bring
  the old network's line back for nothing: this device's own record,
  carried with the old generation, was read as a device still on it.
- A record written on 1.7.0 while another device was still on 1.6.1 had no
  second copy anywhere until that device updated. While the old network's
  line runs beside the new one, every private record and backup is written
  to both, so the 1.6.1 device holds it too and a reset recovers it.
- An identity whose web key became known only after its first start on
  1.7.0 never carried that key's signatures from the old network. The
  moment the key is known, the carry is owed and runs on the next round.

## [1.7.0-beta9] - 2026-10-27

What the beta8 runs found.

### Fixed
- An amendment that moved to the new network showed as its own signature
  beside the one it amended, and the Overview counted both. The moved
  amendment still named the old copy of its original; the fold follows the
  move now, so Sign It shows the amendment with its original folded under
  it and the Overview counts one signature and one amendment.
- A new identity's enrollment key was not published on the new network.
  The identity registered with its account a moment before its network
  came up, the publish failed once and was not tried again. It is kept
  and published on the next devices round.
- A new identity on one device asked the network for its own signatures a
  second time, as if it were another device's, on every refresh. It asks
  only for its other devices and its web key now.

## [1.7.0-beta8] - 2026-10-27

What the first beta7 run found.

### Fixed
- An identity that came from a web account showed 0 signatures once it
  ran on the new network alone. Its web-era signatures had moved with it;
  the Vault asked the new network only for its devices' signatures and
  never for the web key's. It asks for both now.

## [1.7.0-beta7] - 2026-10-27

What the beta6 gate found: three computers now run the new network alone.

### Fixed
- The sidebar said "Holochain - still starting" for the whole session,
  with a blue dot and the Devices chip never ready, once an identity ran on
  the new network alone. Everything worked meanwhile; the badge was asking
  the old network's cells. It asks the network the identity is on, and
  says "Starting up" until the cells answer.
- The first reads after opening a Vault on the new network alone raced
  the cells for a few seconds and skipped the first devices round. The
  new network now waits for its cells before the Vault is ready, as the
  old one did.

### Changed
- Activity says "Your Vault synced to the new network", once per device:
  the device that wrote records says what it synced, one that found them
  there says everything was already synced. The old line's signature
  count read as a loss on the devices that had none of their own to
  carry.
- "Switched to <identity>" no longer says "on this device"; the line
  already names the device it happened on.
- Settings → Devices says "Syncing your Vault to the new network … Nothing
  to do." while a move runs.

## [1.7.0-beta6] - 2026-10-26

What the beta5 gate found, on three computers and one shared identity.

### Fixed
- The Overview and the Sign It list counted a signature twice after the
  move on a computer that had listed it before: the cached entry from the
  old network stayed beside its copy on the new one. The copy now retires
  the old entry, in the list and in the cache it loads from.
- A file signed just now showed as "File" until the next refresh said
  "Image" (or "Audio", "Video"). The new row carries its kind from the
  start.
- Settings → Devices spoke about the move beside the heading for good.
  It now says "Moving your records … N of M" under the heading only while
  a move runs; the finished move is a line in Activity.
- The log line for a catch-up pass that completed the carry of a web
  account's signatures was missing; every pass that writes anything now
  logs what it carried and whether the move is complete.

## [1.7.0-beta5] - 2026-10-26

The beta that moves the Vault to Holochain 0.7.1. (beta4 was never cut: the small fixes planned for it ship here, with the move.)

### Added
- **Your records move to the new network.** The Vault now runs its records
  on the Holochain 0.7 line. On the first unlock after this update, with
  both lines running, your private records and your own Sign It signatures
  (with their revocations and thumbnails) are copied to the new network,
  the counts are compared, and only then does this identity start writing
  there. Nothing on the old line is changed or removed; a device that has
  not updated keeps working on it, and what it writes there reaches the
  updated devices within a minute. Settings → Devices says when the move
  happened and what it carried; `GET /status` says which line
  (`records_on`) an identity's records are on.
- **An identity created on this version lives on the new network only.**
  It never starts the old Holochain line, never writes to it, and its
  devices find each other and exchange backups over the new network alone.
  An identity restored from its recovery phrase, added from another device,
  or brought over from a web account also starts on the new network, and
  runs the old line only while something of it is still there: a device of
  the identity that has not updated, or the signatures a web account made
  before it moved into a Vault, which the Vault carries across itself. Once
  every device has moved, the old line stops starting on its own.
- **Your devices are on the public record.** The identity's enrollment key
  and every device removal are published on the new identity network, so
  a device can check its own standing without asking Flowsta, and a removed
  device stands down the moment it reads it.
- **Rename this device.** Settings → Devices names each device after its
  computer. The name of this device can now be changed there; the other
  devices and the apps that list your devices see the new name within a
  minute.
- Flowsta's dashboard can take your picture back to the Vault's own default
  face on every device, instead of writing a generated image in as a
  picture.

### Fixed
- The Vault is ready the moment its first Holochain line is, and the
  second line follows in the background. Until now apps asking the Vault
  waited for both, which on a first run took up to half a minute more.
- A second copy of the Vault launched for the same account now brings the
  running one to the front and leaves, instead of running beside it on the
  next port. On Windows up to three had stacked up over weeks.
- "Your private data is on its way" showed on an identity restored on its
  only device, with nothing coming. It now shows only while there is
  another device to wait for, names that device and says what would make
  the things arrive; the only device says so in one quiet line.
- Settings → Devices said "last heard from" with the time inside the other
  device's own record, which can be a day old while that device is online
  right now. The row now uses the later of the two and says which it is.
- The first round after an update could take minutes on a cold network and
  its first write of this device's record could time out and wait five
  minutes for the next full round. A failed write is tried again the next
  minute, and a slow round logs how long each of its steps took.
- Fetching another device's app backups waited up to three minutes per
  copy for a device that is closed or asleep. A device not heard from this
  session gets one short try each round until it is.
- A usage event the server will never accept was retried every half hour
  for good, without a reason in the log. It is now dropped once, with the
  server's reason logged; events the server may accept later are kept.
- Signing in or registering with a device clock that is off: the Vault
  signs again with the server's time and retries once, so a wrong clock no
  longer blocks a person.
- An app's signing request with no answer in time is now reported as a
  timeout, like every other request that waits for your approval, not as a
  denial.
- Removing an identity picks a remaining one the next launch can find, so
  the setup wizard no longer appears when an identity last unlocked on an
  old version is the one left.
- The identity's recovery lookup hash no longer travels in a web address
  when a network bundle is downloaded; it goes in a request header, out of
  request logs.
- Two certificate-verification libraries updated to their patched point
  releases.

## [1.7.0-beta3] - 2026-10-26

### Added
- **A second Holochain line runs beside the first.** On unlock the Vault
  now starts a Holochain 0.7.1 conductor and its own key store next to the
  0.6.1 ones, under the same identity key, running the identity and
  signing networks of the new line. Nothing moves yet: every app still
  talks to the 0.6 line, and your records stay where they are. If the new
  line cannot start, the Vault carries on as before and says so in its
  log. The status your Vault answers on this computer lists both lines.
- A password change, a relocation of your data and a full erase handle
  the new line's key store and database the same way they handle the
  first line's.

### Fixed
- **Two key stores under one identity no longer collide on macOS.** On a
  long profile path each key store's socket moved to the same short
  runtime path, so the second one took over the first's and the conductor
  could not start on a fresh install. Each key store now has its own.
- A conductor that answers "cell not running" while it is still joining
  the network is retried like the older "cell disabled" answer, instead of
  being treated as a failure.
- The node-manifest signing dialog waits ten minutes for your decision
  instead of two.

## [1.7.0-beta1] - 2026-10-24

The Holochain 0.7.1 release. Its first beta carries only the two items
below, so that Flowsta can publish signed node manifests and move its
servers to the new network line before any Vault does; later betas bring
the Vault's own 0.7.1 conductor.

### Added
- **The Vault signs node manifests.** A linked release tool can ask the
  Vault to sign a Flowsta node manifest, the document that tells every
  Flowsta server on a channel which conductor images, DNAs and agent to
  run. The Vault works out the statement itself from the manifest, shows
  the channel, sequence, every generation with its image digest and DNAs,
  the agent digest and every advisory, and signs with your identity key
  only when you approve. The general-purpose signing route keeps refusing
  Flowsta protocol statements.

### Changed
- **Websites learn which identity your Vault holds only if you signed in
  there.** The status your Vault answers on this computer still tells any
  page whether a Vault is installed and unlocked, but your identity, agent
  key and permanent ID now go only to Flowsta's own sites, sites you
  remembered, apps you linked, and local programs. Before, any page you
  visited could read them.

## [1.6.1] - 2026-10-20

### Highlights
- **Apps keep your private data in step across your devices.** An app built
  with the Flowsta SDK can keep one private network on all of your devices,
  read the copy any one of them made, and show which of your devices are
  reachable right now. When an app saves a backup, the Vault tells your
  other devices within seconds, and they copy it within about a minute
  while their Vaults are unlocked.
- **Signing in is one step at a time.** Requests from apps show one dialog
  at a time; the next appears when you answer the first. A request that
  arrives while the Vault is unlocking waits for you, and after you answer,
  the window steps back so you land in the app or page that asked.
- **A desktop app can open its website signed in.** A linked app can have
  the web sign-in signed for its own website, so it opens already signed in.
- **Adding a device shows its progress.** "Your private data is on its way"
  shows how far your records and app backups have got, Settings → Devices
  shows it for each device, and a new device lists all your devices from
  the start.

### Added
- Settings → Devices says what is moving ("Getting 1 backup from <device>")
  and shows "Checking with your other devices..." while it asks them.
- The Overview's Backups card sums up the copies from your other devices in
  one line ("2 made here, 1,795 from <device>"); Your Data lists them by
  device.
- A device that drops off Flowsta's meeting point after a spell offline puts
  itself back within a minute, without a restart.

### Changed
- Clearer dialogs: "Connect <app>?" and "Sign-in request" name the app, your
  DID is called your permanent ID, and the remember option reads "Approve
  this app without asking next time". A sign-in from a browser on this
  computer reads "Approve this sign-in?", and the unlock screen says when a
  sign-in is waiting and which app asked.
- Disconnect in Connections asks in place, with Cancel and Disconnect.
- Signing a file for an app without publishing it says the signature goes
  back to that app, not to the Sign It network.
- Sign It's licensing option reads "Open to licensing inquiries".

### Fixed
- Lots of private data no longer slows your computer or stalls a new device:
  the Vault reads each record once and keeps it sealed with your key, runs
  one check at a time, and reads what is new a hundred records at a time.
- A sign-in handed over from Safari, Brave or a phone shows its approval as
  the link arrives, including after you unlock.
- A sign-in page that asks twice no longer fails; both requests wait on one
  approval.
- A backup copy that missed is tried again within a minute.
- The Overview and Your Data count the backups kept from your other devices.
- A device being added waits until your private data has arrived before
  saying it has everything, and every device shows the same state for it.

### Security
- A remembered desktop app is approved without a dialog only when its
  request carries the key the app linked with.
- `rustls` 0.23.46, with the fixes for RUSTSEC-2026-0285, -0346, -0348 and
  -0349.

### For apps
- `POST /app-secret`: a secret derived from your identity and scoped to the
  calling app, the same on every one of your devices.
- `GET /devices`: the person's devices and when this Vault last heard from
  each, with `catching_up` and `known_count`.
- `/backup/retrieve` can name a device (`across: "devices"` + `device`), and
  `/backup/list` names the other devices (`name`, `platform`, `generation`).
- `app_agent_pub_key` on `/authenticate` keeps return sign-ins silent for a
  remembered desktop app.
- A linked desktop app may have the web-login challenge signed for its own
  client or its declared companion web app.
- Every sign-in request is logged with its origin, client and outcome.
- `@flowsta/holochain` 3.9.0 and later carries all of these (`getAppSecret`,
  `getAppNetworkSecret`, `localAgentPubKey`, `openWebSignedIn`) and
  `keepRegistered`.

The thirteen betas (2026-10-15 to 2026-10-20) are listed below for the record.

## [1.6.1-beta13] - 2026-10-20

### Fixed
- **Signing a file for an app says where the signature goes.** When an app
  asks you to sign a file without publishing it, the dialog now says the
  signature goes back to that app, not to the Sign It network. It said the
  signature would be publicly verifiable, which is true only of a published
  one.
- Sign It's licensing option reads "Open to licensing inquiries".

### Security
- `rustls` 0.23.46, the TLS library behind the connection to Flowsta's
  meeting point, with the fixes for RUSTSEC-2026-0285, -0346, -0348 and
  -0349.

## [1.6.1-beta12] - 2026-10-20

### Fixed
- **`GET /devices` says when it is still catching up.** Just after a start
  or an unlock, while the identity's records are being read, the list could
  be short or empty; it now carries `catching_up` and `known_count` (how
  many devices this Vault already knows of), so an app shows "catching up"
  instead of "this is your only device".

## [1.6.1-beta11] - 2026-10-20

### Added
- **Apps can show which of your devices are reachable now.** An unlocked
  Vault tells your other devices it is there every two minutes, and each
  Vault notes when it last heard from each one. Linked apps read the list
  with `GET /devices` (name, platform, whether it is this device, when it
  was last heard), so a change that waits for a locked or sleeping device
  can say so.

## [1.6.1-beta10] - 2026-10-20

### Changed
- **A change reaches your other devices in about a minute.** When an app
  saves a backup, the Vault tells your other devices within seconds, and
  they copy a newly announced backup at their next check, each minute.
  Before, both waited for a five-minute round, so a change could take up
  to ten minutes. A copy that keeps failing (the other device asleep)
  still retries on the slower schedule.

### Fixed
- **The meeting-point check no longer warns about the open fallback
  servers.** The conductor registers only with the server it started on;
  this device being listed on a fallback too is extra reach, said once,
  not a sign that its own registration stalled.

## [1.6.1-beta9] - 2026-10-19

### Fixed
- **The meeting-point check registers each note once** and no longer reads
  a full listing on Flowsta's shared network as a sign that this device had
  dropped off. beta8 re-registered there every minute and logged it.

## [1.6.1-beta8] - 2026-10-19

### Fixed
- **A backup that missed is tried again within a minute.** When your other
  device didn't answer, the copy waited for the next round five minutes
  later. It is now asked for each minute while copies are still to come.
- **A device being set up no longer says it has everything while backups
  are still on their way.**
- **A device that drops off Flowsta's meeting point puts itself back.**
  After a spell with no connection, a device could stay unlisted there
  for good, so your other devices could not find it until the Vault was
  restarted. The Vault now checks every minute and re-registers itself,
  without a restart; its conductor's logs from the previous run are kept.

### Changed
- **The Overview's Backups card sums up the copies from your other devices
  in one line**, for example "2 made here, 1,795 from LinuxLappy" or
  "from 3 other devices". Your Data lists them by device.
- **Devices says what is moving.** Under this device: "Getting 1 backup
  from Erics-MacBook-Air" while copies are on their way. Another device
  catching up reads "Catching up with a change made here" instead of
  "Syncing a recent change".

## [1.6.1-beta7] - 2026-10-17

### Fixed
- **The Overview counts backups kept from your other devices.** The Backups
  card said "No backups yet" on a device holding copies of another device's
  backups (Your Data listed them). Its setup progress now also shows as soon
  as the Overview opens.
- **Your Data's App Backups total includes the copies kept from your other
  devices.** It read "3 apps · 0 B" on a device holding only copies.

## [1.6.1-beta6] - 2026-10-17

### Fixed
- **Lots of private data no longer slows your computer or stalls a new
  device.** The Vault read every one of your private records one at a time
  each time it checked your devices, every 30 seconds. With thousands of
  records each check took minutes, the checks piled up, and a device being
  added stopped receiving. The Vault now reads a record once and keeps it,
  sealed with your key, runs one check at a time, and reads what is new a
  hundred records at a time.
- **A device being added no longer says it has everything too early.** It
  waits until your private data has actually arrived, along with the list of
  app backups that comes with it.
- **Your other devices update at once.** When you add a device, the others
  list it straight away instead of at their next check.
- **Every device shows the same state.** A device still receiving your
  private data shows as receiving on all your devices, instead of "Has
  everything up to..." on the others.

### Added
- **Progress while a device is set up.** "Your private data is on its way"
  shows how far your records and app backups have got, and the Devices page
  shows it for each device.
- **"Checking with your other devices..."** on the Devices page while it asks
  them.

## [1.6.1-beta5] - 2026-10-16

### Fixed
- **A new device lists all your devices from the start.** A device you just
  added showed only the devices that had been online since, until each of
  the others was opened. It now asks your other devices for the full list
  straight away, over your own private network.

## [1.6.1-beta4] - 2026-10-16

### Fixed
- **A sign-in no longer fails when a page asks twice.** When a sign-in page
  sent the same request twice (for example right after switching identity),
  the first one failed with "Vault sign-in failed" while the approval stayed
  on screen. Both now wait on the one approval and both get your answer.
- **The browser comes back in front after you answer.** When a browser link
  or a waiting sign-in brought the Vault forward, the Vault now always steps
  back once you approve or decline, including right after you unlock.

### Changed
- **Clearer sign-in prompts.** A sign-in from a browser on this computer reads
  "Approve this sign-in?" instead of asking about another device. A sign-in
  from an app you linked names the app on the unlock screen, for example
  "Your Own AI asked to open yourownai.net signed in."

## [1.6.1-beta3] - 2026-10-15

### Changed
- **Back to the browser after a handed-over sign-in.** When a browser sign-in
  brings the Vault forward, approving or declining puts the Vault back where it
  was, so the page you were signing in to is in front again.
- **The waiting sign-in says what it is.** The unlock screen reads "A sign-in is
  waiting" and that a browser asked to sign in, instead of naming another device.

### For apps
- Every sign-in request is logged with its origin, client and outcome, so a
  failed sign-in can be traced from the Vault's log.

## [1.6.1-beta2] - 2026-10-15

### Fixed
- **A sign-in handed over from a browser shows its approval.** When Safari,
  Brave or a phone passed a sign-in to the Vault with a code, the Vault came
  to the front but showed nothing to approve, and the code was hidden behind
  it on the web page. The approval now appears as the link arrives, and a
  code that arrives while the Vault is locked shows after you unlock.
- **Your Own AI opens its website signed in.** The Vault now accepts the
  website's full client id when a linked app asks it to sign the web
  sign-in, so See plans opens yourownai.net signed in instead of falling
  back to the sign-in page.

## [1.6.1-beta1] - 2026-10-15

### Highlights
- **Signing in to apps is one step at a time.** Requests from apps now show one
  dialog at a time; the next appears when you answer the first. A request that
  arrives while the Vault is still unlocking is no longer lost, and after you
  approve or decline, the window steps back so you land in the app that asked.
- **Dialogs say it plainly.** "Connect Your Own AI?" and "Sign-in request" name
  the app; the list of what it can use calls your DID your permanent ID; the
  remember option reads "Approve this app without asking next time".
- **Disconnect asks once, in place.** In Connections, Disconnect shows what
  happens on the row itself, with Cancel and Disconnect, instead of a browser
  prompt.

### Security
- A remembered desktop app is approved without a dialog only when its request
  carries the key the app linked with. Browsers set their own origin; a
  native process can claim any, so without the key the dialog shows.

### For apps
- **Open your web app signed in.** A linked desktop app may have the Flowsta
  web-login challenge signed for its own client, or for the companion web app
  its registration declares, so its web app opens already signed in and the
  browser never has to reach the Vault (`@flowsta/holochain` 3.9.0
  `openWebSignedIn`). Any other client, or an app that is not linked, is
  refused as before.
- **`app_agent_pub_key` on `/authenticate`**: send the key your app linked
  with to keep return sign-ins silent for a remembered desktop app
  (`localAgentPubKey` in the SDK).
- **`POST /app-secret`**: a secret derived from your identity and scoped to the
  calling app, the same on every one of your devices. An app uses it to keep
  its own private network or data key identical across your devices without
  ever holding your recovery material.
- **`/backup/retrieve` can name a device** (`across: "devices"` + `device`),
  so an app reads one particular device's backup copy instead of the newest.
- **`/backup/list` names the other devices**: each `other_devices` entry now
  carries the device's `name`, `platform` and network `generation` from the
  device registry, so an app can say which device it synced with and when one
  needs the update.

### Dev harness
- The dev `connect` op takes an `origin` and an `app_agent_pub_key`, so the
  real app routes can be driven against a test instance.

## [1.6.0] - 2026-10-06

### Highlights
- **Your identity on every desktop device you own.** Add a second Vault with a code
  shown on the new device and typed on one you already have, or with your
  recovery phrase. It becomes your identity as fully as the first: it signs
  in, approves, signs files and holds your private data. Your records,
  profile picture, connections, remembered sites, app backups and activity
  follow by themselves. Settings → Devices lists your devices, shows when
  each was last seen, and removes one.
- **Only you can add devices.** Your recovery phrase is the key to adding a
  device. An identity made before this release gets that protection when
  you enter the phrase once; it takes effect in 7 days, so nobody who merely
  holds one of your devices can get there first.
- **A locked Vault keeps syncing.** Lock it and your other devices keep
  receiving its changes and it keeps receiving theirs. "Lock and stop
  syncing" stops that too. Nothing is approved while locked.
- **Removing a device holds.** A removed device can no longer sign in or
  approve as you and stops syncing; the next time it is on it says so and
  offers to be added back or erased. Your other devices are told when a
  device is added or removed.
- **Apps follow you across devices.** An app you connected is known on your
  other devices: when it links there, the Vault says you already use it on
  another of your devices, and a Disconnect made anywhere disconnects it
  everywhere. Apps can read their newest backup from any of your devices.

### Added
- Settings → Devices: add a device (a code from the new device, typed here),
  enter your recovery phrase once, who can add devices, remove, and each
  device's standing ("Up to date - last seen", "Syncing a recent change",
  "Has everything up to", "Not seen since", "Being set up").
- The lock screen: "Locked - still syncing" and "Lock and stop syncing"; a
  removed device is told and offered "Add this device back" or "Erase".
- Joining by code: the new device's screens say what is happening ("Code
  received. Choose Add device on your other device."), and the device that
  approves shows "Waiting for <device> to start..." then "<device> has
  started and is one of your devices." A system notification tells your
  other devices a device was added.
- Joining by recovery phrase: the done screen narrates "Looking for your
  other devices..." → "Found <device>. Your things are arriving." →
  "Your things are arriving from your other devices"; "Lost your only
  device? Restore from an export file" is a quiet link.
- A device that joined says your private data is on its way until it has all
  arrived, profile picture included.
- One Activity feed across your devices, each line marked with its device.
- Signatures made on any of your devices are listed on all of them, and a
  signature made elsewhere appears here within a couple of minutes.
- The Backups card and Your Data show the copies this device keeps of the
  backups made on your other devices ("made on <device>, kept here and in
  your exports").
- Export Data is format 3.0: every key this device holds and the copies of
  your other devices' app backups.
- The status line reads "Holochain - still starting" until your records
  answer, which takes a few minutes after opening or switching identity;
  the devices chip and Settings → Devices say they are checking meanwhile.
- For apps: `/backup/retrieve` takes `across: "devices"` and answers
  `from_device`; `/backup/list` adds `other_devices`. SDK
  `@flowsta/holochain` 3.7.0 carries both.

### Changed
- Connections shows one row per app: its link and what it may see, whether
  it signs you in without asking, and its requests, with one Disconnect.
- The link dialog says "You already use this app on another of your
  devices" when you do.
- Choosing an identity on the lock screen puts the cursor in the password
  field.
- The app says "device" throughout. After entering your recovery phrase
  once the confirmation reads "Done."
- The Vault's network node writes its own log at warning level.

### Fixed
- Signatures from another identity on the same machine no longer appear in
  an identity's list, and a row an earlier session left in the cache is
  dropped at unlock.
- Opening the Vault while its network is still starting no longer reads as
  "no signatures"; the list keeps what it has and fills in.
- The devices count on a device that already knows its siblings shows that
  count from the start, in grey, until the round confirms.
- A removed device no longer counts against the sign-in rate limit of every
  device on the same network.
- A removal written while the removed device was offline is no longer
  undone by that device's next routine refresh.
- Export filenames use the local date.

The five betas (2026-10-05 to 2026-10-06) are listed below for the record.

## [1.6.0-beta5] - 2026-10-06

Fifth beta of multi-device. Test with a fresh identity, not the one you rely on.

### Fixed
- A device that joined says your data is on its way until it has all arrived, including when the email came with the code.

### Changed
- Settings → Devices: "Add a device" is two steps (the new device shows a code; type it on a device you already have and approve). An identity made before 1.6.0 asks for your recovery phrase once as the first step, since it fills in what a new device needs. "Who can add devices" is its own section.
- Choosing an identity on the lock screen puts the cursor in the password field.

## [1.6.0-beta4] - 2026-10-06

Fourth beta of multi-device. Test with a fresh identity, not the one you rely on.

### Fixed
- Another identity's signatures no longer linger in the list from an earlier session on the same machine.
- Opening the Vault while its network is still starting no longer reads as "no signatures"; the list keeps what it has and fills in.
- A signature made on another of your devices appears here within a couple of minutes without any action.
- The devices count on a device that already knows its siblings shows that count from the start.

### Changed
- The status line reads "Holochain - still starting" until your records answer; this takes a few minutes after opening or switching identity. The devices chip and Settings → Devices say they are checking meanwhile.
- A device being added lists itself under Settings → Devices as "being set up" until its first record is written, and the Overview says what is still on its way.
- Settings → Devices shows when each device was last seen.

## [1.6.0-beta3] - 2026-10-05

Third beta of multi-device. Test with a fresh identity, not the one you rely on.

### Fixed
- A signature made on another of your devices appears on this one without locking and unlocking.

### Changed
- Wording: the app says "device" throughout.

## [1.6.0-beta2] - 2026-10-05

Second beta of multi-device. Test with a fresh identity, not the one you rely on.

### Fixed
- A device added while another identity was locked and still syncing now starts syncing by itself.
- Signatures made on any of your devices are listed on all of them.
- The signature list of an identity holds only that identity's signatures after switching identities.
- A profile picture set before 1.6.0 reaches a device you add.
- The devices count reads "2 devices" on a device that has just been added.

### Changed
- After entering your recovery phrase once in Settings → Devices, the confirmation reads "Done."

## [1.6.0-beta1] - 2026-10-05

First beta of multi-device. Test with a fresh identity, not the one you rely on.

### Added
- Your identity on several devices. Add a device with your recovery phrase or with a code typed on a device you already have; your private records, connections, remembered sites and app backups follow. Settings → Devices lists your devices and removes one.
- A locked Vault keeps syncing with your other devices. "Lock and stop syncing" stops it.
- Apps can ask for the newest backup on any of your devices (`across: "devices"`).
- Exports carry every key this device holds and the copies of your other devices' app backups.

### Changed
- The Vault's font ships inside the app; nothing is fetched to show it.

## [1.5.0] - 2026-09-30

### Highlights
- **More than one identity in your Vault.** Add another identity beside the
  one you have, created new or brought with its recovery phrase, and choose
  which one to unlock. One is open at a time: switching locks the Vault and
  unlocks the other, and the apps you use follow the identity you unlock.
  The identity menu at the top gains Switch identity and Add another
  identity.
- **Made for shared computers.** Your Vault answers only your own computer
  account, so on a family or shared computer each account's browsers and
  apps reach that account's own Vault, and sign-in always uses the identity
  in your Vault.
- **The Overview shows what people see.** The profile card is a miniature of
  your public page: picture and name edit in place, the link opens the page,
  and Copy link and Change are the only buttons. Before a username, one
  panel carries the two remaining steps, verify your email and then pick the
  name. The permanent ID is shown in full, with one sentence on what it is
  for.
- **Messages through your page.** In Settings, let people write to you from
  your profile page. Messages reach you by email and your address is never
  shown. Off unless you turn it on.
- **Quiet on Windows, easy to reopen on the Mac.** The key store and the
  network start with no terminal window on Windows, and on the Mac the Dock
  icon brings the Vault back from the menu bar.
- **A clearer setup.** Step labels per journey, headings that say what to
  do, the recovery phrase explained as the key to your identity rather than
  the identity itself, and the phrase pages in two short paragraphs.

### Added
- Identity picker at unlock, with each identity's picture, name and
  username.
- Add another identity: create a new one, or bring one with its recovery
  phrase. Every new identity is born in its own folder.
- Settings offers Remove this identity from this device (when two or more
  are here; the others stay) and Erase everything on this device (every
  identity; the confirm says how many). The unlock screen's
  forgot-password path removes only the identity you selected.
- The Vault names the identity it holds even while locked, counts every
  identity change on this device, and carries a per-process id, so apps can
  tell a switch from a restart (bridge `/status`: `active_identity`,
  `identity_epoch`, `instance_id`).
- Sign-in pages find the right Vault on shared computers: the page opens a
  `flowsta://claim` link that only the current user's Vault receives, and
  the Vault lists the claim in its status.
- An app that asks to link an agent already linked to another identity on
  this device is refused, naming that identity: one app agent, one
  identity.
- Priority support link under the plan in the identity menu, for paid
  plans.
- When a sign-in is refused for a stale timestamp, the message says how far
  the computer's clock is off and how to fix it.

### Changed
- The Vault answers only processes of its own computer account; a request
  from another account is refused with `other_user`.
- Windows: the key store and the network start with their console window
  already hidden.
- Every page rebuilds when the identity the Vault shows changes.
- Unlocking a different identity than last time is written to the Activity
  page ("Switched to … on this device"), and the dashboard says the Vault is
  switching while its network starts.
- Requests that name an expected identity are checked on reads as well as
  writes, and checked again after any unlock or approval wait.
- The email verification step shows before a username can be picked, with
  Resend and Check again.
- Info notices use the primary button for their action.
- Import after a restore waits for the network with a narrated spinner
  instead of failing while it starts.
- The build type-checks before it bundles.

### Fixed
- macOS: clicking the Dock icon while the Vault is hidden to the menu bar
  shows the window.
- The activity log is per identity: switching no longer carries one
  identity's entries into another's file.
- A cached sign-in token is tied to the identity that obtained it and
  dropped on reset.
- Key store or network processes left by an earlier launch are stopped at
  start; those of another running Vault, and their threads, are left
  alone.
- Signature polls that land on a locked Vault no longer try to restart the
  network.
- Setup wizard: the flowsta.com move line names the date again.

## [1.5.0-beta.5] - 2026-09-30

Everything in beta.4, plus:

### Changed
- **Your Vault answers only your own computer account.** On a computer
  with several user accounts, each account's browsers and apps reach that
  account's own Vault. A Vault running in another account does not answer
  them, so signing in always uses the identity in your own Vault.

## [1.5.0-beta.4] - 2026-09-30

Everything in beta.2, plus two things the drives found.

### Fixed
- **Windows: no more terminal windows.** The key store and the conductor
  used to open a console window each time they started, which the Vault
  then hid a moment later. On Windows 11 with Windows Terminal as the
  default terminal that window was never found, so it stayed on screen,
  and closing it by hand stopped the conductor. Both processes now start
  with their console window already hidden.
- **macOS: the Dock icon opens the Vault.** With the Vault hidden to the
  menu bar, clicking its Dock icon did nothing; only the menu bar's Open
  item brought it back. The Dock click now shows the window.

## [1.5.0-beta.2] - 2026-09-29

Everything in beta.1, plus what the first drive found.

### Fixed
- **Every page follows the switch.** After switching identity or adding
  one, the Overview, Your Data and the rest showed the identity you had
  switched from until a manual refresh. The Vault now rebuilds its pages
  when the identity it shows changes.
- **Reset with two identities no longer strands the other one.** Settings
  now offers two actions: Remove this identity from this device (shown
  when two or more are here; the others stay and the Vault opens on the
  unlock screen with them) and Erase everything on this device (every
  identity; the confirm says how many). The unlock screen's forgot-password
  path removes only the identity you selected, after a confirm that names
  it.

## [1.5.0-beta.1] - 2026-09-29

### Highlights
- **More than one identity in your Vault.** Add another identity beside the
  one you have, created new or brought with its recovery phrase, and choose
  which one to unlock. One is open at a time: switching locks the Vault and
  unlocks the other, and the apps you use follow the identity you unlock.
  The identity menu at the top gains Switch identity and Add another
  identity.
- **The Overview shows what people see.** The profile card is a miniature of
  your public page: picture and name edit in place, the link opens the page,
  and Copy link and Change are the only buttons. Before a username, one
  panel carries the two remaining steps, verify your email and then pick the
  name. The permanent ID is shown in full, with one sentence on what it is
  for.
- **Messages through your page.** In Settings, let people write to you from
  your profile page. Messages reach you by email and your address is never
  shown. Off unless you turn it on.
- **A clearer setup.** Step labels per journey, headings that say what to
  do, the recovery phrase explained as the key to your identity rather than
  the identity itself, and the phrase pages in two short paragraphs.

### Added
- Identity picker at unlock, with each identity's picture, name and
  username.
- Add another identity: create a new one, or bring one with its recovery
  phrase. Every new identity is born in its own folder.
- The Vault names the identity it holds even while locked, counts every
  identity change on this device, and carries a per-process id, so apps can
  tell a switch from a restart (bridge `/status`: `active_identity`,
  `identity_epoch`, `instance_id`).
- Sign-in pages find the right Vault on shared computers: the page opens a
  `flowsta://claim` link that only the current user's Vault receives, and
  the Vault lists the claim in its status.
- An app that asks to link an agent already linked to another identity on
  this device is refused, naming that identity: one app agent, one
  identity.
- Priority support link under the plan in the identity menu, for paid
  plans.
- When a sign-in is refused for a stale timestamp, the message says how far
  the computer's clock is off.

### Changed
- Unlocking a different identity than last time is written to the Activity
  page ("Switched to … on this device"), and the dashboard says the Vault is
  switching while its network starts.
- Requests that name an expected identity are checked on reads as well as
  writes, and checked again after any unlock or approval wait.
- The email verification step shows before a username can be picked, with
  Resend and Check again.
- Info notices use the primary button for their action.
- Import after a restore waits for the network with a narrated spinner
  instead of failing while it starts.
- The build type-checks before it bundles.

### Fixed
- The activity log is per identity: switching no longer carries one
  identity's entries into another's file.
- A cached sign-in token is tied to the identity that obtained it and
  dropped on reset. A reset followed by another restore within twenty
  minutes could confirm the wrong email.
- Orphaned key store or network processes left by an earlier launch are
  stopped at start.
- Signature polls that land on a locked Vault no longer try to restart the
  network.
- Setup wizard: the flowsta.com move line names the date again.

## [1.4.0] - 2026-09-17

### Highlights
- **Your identity has its own folder.** The Vault now keeps everything
  that belongs to an identity - its vault file, key store, network data,
  backups and activity - under one folder of its own. An existing Vault
  moves itself there at the first unlock after upgrading, in one step,
  with nothing to do and nothing to re-enter. This is the groundwork for
  switching between identities in a coming release.
- **Restoring got a straight path.** After a recovery-phrase restore the
  wizard asks the one question that matters: import your export now, or
  continue without. Importing brings back your private records, your app
  backups and now your email, and the Vault lands on the Overview.
- **A restored Vault says what is happening.** Until the network has
  returned your signatures, the Overview and Sign It say "Syncing from the
  network" instead of "Sign your first file".
- **Your Data reads simpler.** Export Data and Import Data, with Export and
  Import buttons, and shorter explanations throughout.
- **Every Mac gets the new layout.** The key store now starts even when the
  data folder path is longer than macOS allows for its socket, which would
  otherwise have kept many Macs on the old layout.

### Added
- **Import restores your email.** A recovery-phrase restore cannot know
  your email (Flowsta keeps only a fingerprint of it). Your export carries
  it, and importing confirms it with Flowsta the same way the "Add the
  email you registered with" card does. A changed address is refused and
  never stored; offline, the card simply stays for later.
- **The wizard's import-or-continue choice** after a phrase restore, with
  the import running right there and a one-line result. The Overview card
  remains for a Vault closed before answering.
- **App backups are written with an identity-level key.** Older backups
  still read; they are re-encrypted the next time they are written.

### Changed
- **Per-identity folders.** Identity files live under `identities/<id>/`;
  device-level files (settings, the autostart marker, the active-identity
  marker) stay at the top of the data folder. Reset Vault erases exactly
  one identity's folder and never stops early.
- **The move keeps a safety copy of the old key store** until the next
  unlock, or until a password change has proven the new store.
- **Wizard completion always lands on the Overview**, so a reset started
  from Settings no longer returns you to Settings.
- **Copy.** Your Data: Export Data / Import Data, Export / Import, two-line
  explanations. The restore card: two lines and two buttons, Import and
  Start fresh. An import of a file that holds no records now says so ("Nothing
  to bring back", or "Your email is back" when that is what came back)
  instead of suggesting you picked the wrong file.

### Fixed
- macOS: a data-folder path over the socket limit no longer stops the key
  store from starting; it uses a short runtime path instead.
- Reset Vault on the new layout removes the whole identity folder in one
  go and reports the first error instead of stopping silently.
- Backup metadata records which identity wrote each backup.

### For developers
- `import_vault_export` takes `apiUrl` and returns `email_status`
  (`restored` | `mismatch` | `unreachable` | `already_set` | `absent`).
  Exports are unchanged: the full export has carried `you.email` since 1.3.0.
- Debug builds: `/dev/status` reports `layout` (`legacy` | `partitioned`)
  and `identity_root`; the create leg of the bridge matrix asserts the move.

## [1.3.0] - 2026-09-14

### Highlights
- **Your email is decided in the Vault.** When an app asks for it, the
  Vault shows the address it would share and you allow or decline there.
  Nothing is typed on a web page any more, and Connections shows which
  apps have it, with Stop sharing on each.
- **The Vault decides who is signing in.** A remembered browser session no
  longer outranks the identity in your Vault: a different identity signs in
  afresh, a locked Vault brings its unlock screen forward and carries the
  sign-in on, a closed one asks to be opened.
- **An Activity page.** Sign-ins and whether they were remembered, emails
  shared or withdrawn, sites remembered and forgotten, apps unlinked, your
  email and password changes - next to signatures, backups and links. Kept
  on this device only.
- **Your email, handled end to end.** Change it from Settings, type it
  twice when creating an identity, and a restored or older Vault asks for
  it once and confirms it against the account. Existing users meet that
  question at the first unlock after upgrading.
- **The Vault tells you when a newer version is out.**
- **Sturdier under the hood.** Files are never left half-written, a
  password change is all or nothing with a key store that repairs itself,
  and "wrong password" means the password.

One deliberate change in what "remember" means: a site you chose to
remember now stays remembered across locking the Vault and across
restarts, until you revoke it in Connections. Until now the Vault forgot
every remembered site the moment it was locked or relaunched.

### Added
- **An Activity page, and a Vault that remembers what happened.** Every
  sign-in (and whether a remembered site let it through without asking),
  every email you shared with an app or stopped sharing, sites remembered
  and forgotten, apps unlinked, your email and password changes, and the
  moment your identity was created or restored on this device - all
  listed newest first, grouped by day, alongside signatures, backups and
  app links. The Overview shows the latest three with a link to the rest.
  The log lives only on this device and is never sent anywhere.
- **A Vault without your email asks for it once.** Flowsta keeps only a
  fingerprint of your address, so a Vault restored from your recovery
  phrase - or one created before the Vault held emails - cannot be sent
  it. The Overview asks you to enter the address you registered with;
  Flowsta confirms it matches, nothing is changed or mailed, a wrong
  address is simply refused, and apps you allow can then ask for it.
- **The Vault tells you when a newer version is out.** A notice on the
  Overview names the version, what it brings, and opens the download page;
  dismiss it and it stays quiet until the next release. Settings, About
  shows "Up to date" or the version available.
- **Apps ask for your email in the Vault, and you decide there.** When a
  registered app requests the `email` scope at sign-in (directly, or
  through a code on another device), the approval dialog shows the address
  that will be shared and says plainly that the app receives it as text it
  can keep. Allow files the grant with Flowsta too, so the web consent
  page no longer asks you to type it, and Holochain apps you linked can
  read it from the Vault. Only a verified email is ever offered. A
  remembered site still sees the dialog the first time it asks for email.
- **Change your email from the Vault.** Settings has a Change Email card
  for identities created in the Vault. Flowsta sends a link to the new
  address; the Vault applies the change once you click it (it checks on
  its own while open and at every unlock), keeps the address in the
  identity it holds for you, and tells you that apps you have shared
  your email with get the new address the next time they ask.
- **You type your email twice when creating an identity.** A mistyped
  address used to be locked in the moment the identity was registered.
  The same confirm field appears where the Vault asks for your account
  email after a phrase restore, and when repairing an address that was
  already registered to another account.

### Security
- **An app's email grant belongs to the page that asked.** The Vault only
  treats an email as already shared with an app when the page requesting it
  is that app's linked page or a Flowsta page. Any other page sees the
  approval dialog every time and never files a grant under another app's
  name.
- **The "link this app" dialog shows the requesting page**, so an app's
  name can be checked against where the request came from.

### Changed
- **Sign-ins on this computer use the identity in your Vault.** When a
  browser remembers a sign-in for a different identity than the one your
  Vault holds, the sign-in runs again as your Vault's identity instead of
  silently using the old one. A locked Vault is unlocked first, and a closed
  one is opened first - a remembered sign-in no longer goes through with
  the Vault shut. On phones, and in browsers that cannot reach a Vault, the
  remembered sign-in stands as before.
- **Notices share one look.** The "update needed" bar, and the lock-screen
  messages for a sign-in, profile update, file or another device's code
  waiting on your unlock, now use the same styled notice as the rest of
  the app instead of a full-width strip.
- **Every password field has a show/hide toggle** - setup, restore, the
  account sign-in used when moving a Flowsta account in, the unlock screen
  and Change Password.
- **The first screen offers two ways to start.** Create a new identity or
  restore from a recovery phrase are the choices; moving in an existing
  Flowsta account from the website or the phone app is a link underneath.
  The path itself is unchanged.
- **Email addresses are stored the way Flowsta matches them.** Every place
  you enter your email now trims it and lowercases it before it is saved
  or sent, so an address typed with capitals no longer stops matching the
  account later.
- **"Import my export" on the overview lands on the restore card** in Your
  Data instead of the top of the page.
- **"Remember this site" now means it.** A site you chose to remember when
  approving a sign-in stays remembered across locking the Vault and across
  restarts, until you revoke it in Connections. Before, the Vault forgot
  every remembered site the moment it was locked or relaunched, so the
  approval dialog came back each time.
- **A sign-in that arrives while the Vault is locked brings the unlock
  screen forward and waits for you.** The unlock screen says what is
  waiting - "Sign in to Website-dev, from https://login.flowsta.com" - and
  keeps saying so until you unlock. Unlock, and the same sign-in carries
  straight on to approval - no need to go back to the page and click again.
  If you don't unlock within about a minute the page is told the Vault is
  locked and simply asks again the moment you do.

### Fixed
- **A crash or power cut can no longer leave the Vault's files half-written.**
  The vault file, the connected-app and remembered-site lists, app backups
  and the usage records are written to a temporary file and swapped in
  whole; the vault file also keeps a copy of its last good version. A file
  that cannot be read is set aside instead of being silently treated as
  empty and then overwritten.
- **"Wrong password" now means the password.** A damaged vault file says
  so, and says the password was right.
- **Two freezes fixed.** The Connections page and a Flowsta page reading
  connections at the same moment could lock the whole app and its local
  bridge; so could the status poll landing during a DNA update. Unlock,
  setup, lock, reset and the backup readers also no longer run on the
  window's own thread, so a slow disk no longer freezes it.
- **Damaged files no longer crash the app**: a bad nonce in a vault,
  backup or usage file, a ZIP truncated by one byte, or a file opened with
  a name the system cannot read as text.
- **Sign It's offline "you already signed this" check works.** It called a
  command that did not exist, so it silently never ran without the API.
- **Migrated accounts see their plan and quota again** - the Vault asked
  the server with the retired web key.
- **Remembered apps could be locked out of sign-in by the Vault itself**: a
  profile refresh at every unlock counted as a failed login for Vault
  identities and could exhaust the sign-in limit for the whole network.
- **App links fall back to the local record when Flowsta is having
  trouble**, not only when the network is down; usage reports the server
  skipped are kept for retry; rate limits read as one clear message;
  re-running an interrupted account upgrade after it already finished says
  so instead of failing.
- **Forgetting a remembered site now sticks.** Revoking a site in
  Connections was not written to disk, so the site came back remembered
  at the next launch.
- **Changing your Vault password no longer risks a Vault that opens but
  cannot start.** Two background tasks could re-save the vault under the
  old password moments after a change, leaving the key store and the
  vault file protected by different passwords; on the next launch the key
  store stopped and the sidebar said "try reinstalling". Every save now
  uses the password the Vault is currently unlocked with, the change
  itself is all-or-nothing (if the Vault cannot come back up under the
  new password everything is restored to the current one and the change
  reports the failure), and a key store that no longer opens with the
  password that opened your vault is detected within seconds and rebuilt
  from your vault's own seed instead of failing after several timeouts
  with "try reinstalling". The key store keeps its own log, and the
  sidebar shows the reason whenever the local Holochain stops.

### For developers
- **`@flowsta/holochain` 3.2.0** (additive): `authenticateWithVault` gains
  `clientId` + `scopes` and returns `email` / `emailVerified`;
  `getVaultStatus` and `listVaultBackups` expose the new fields.
- **`POST /authenticate` takes `scopes`** and answers `email` +
  `email_verified` when the user allows; **`GET /status`** serves `email`
  to a linked app holding the grant.
- **Apps can see which labels they have backed up.** `GET /backup/list`
  now includes each app's stored labels, so an app can compare its own
  index against what the Vault holds in one call.
- **Flowsta API**: `POST`/`DELETE /auth/email-grant` (device-signed),
  `POST /auth/confirm-email`, `POST /auth/pending-email-change/collected`.

## [1.2.0] - 2026-08-04

### Fixed
- **Signing in on flowsta.com from Chrome and other Chromium browsers works
  again.** The Vault was refusing to sign the website's login challenge; it
  now recognizes that challenge as first-party and signs it normally.
  Sign-in requests carrying other reserved content are still refused, and
  only Flowsta pages may ask.
- **Profile edits approved from the web update your public page.** A
  name or picture change made on the dashboard and approved in the Vault
  updated the Vault itself but could leave your public profile page
  showing the old name until your next in-app edit.
- The plan status in the header menu loads on demand when the Vault
  started without a connection.
- **Revocation marks stay visible after a reset or restore.** Setting a
  vault up again on a machine that had one before could quietly revert part
  of the signing engine, which hid revocations from your records view. The
  Vault now brings the signing engine current every time it starts.

### Added
- **After restoring your identity, the Vault asks before apps can write.**
  The dashboard offers "import your export" or "start fresh"; until you
  choose, connected apps cannot overwrite or delete backup slots your
  export may be about to fill. A completed import answers the question
  automatically.
- **Backup answers apps can trust.** Retrieving a backup now tells the
  requesting app whether the slot is empty, holds another identity's data,
  or exists but cannot be read - three different answers instead of one
  "not found". Apps use this to avoid ever treating someone else's slot as
  their own.
- **Every response names the identity that answered.** Bridge responses
  carry the Vault's identity while unlocked, and an app can pin any request
  to the identity it expects - the Vault refuses the call if it holds a
  different one, even while locked.
- **A connected app can disconnect itself.** Apps may revoke their own
  identity link through the bridge; disconnecting in the Vault remains
  unchanged.

### Changed
- **After a phrase restore, setup hands you straight to the recovery
  question.** The final screen now explains that the dashboard will ask
  whether to import your export or start fresh, instead of describing
  menu steps to find on your own.
- **Imports report what actually happened.** Importing an export preserves
  each record's original timestamp, counts unreadable and unsupported
  records instead of skipping them silently, and finding nothing new to
  restore is explained plainly rather than shown as a success. Replacing
  existing records is an explicit choice, never the default.

## [1.1.3] - 2026-07-28

### Fixed
- **The Vault now finds its bundled components even when the system can't
  say where the app is installed.** On some Windows machines the installed
  resources folder could not be resolved; the Vault then looked in the
  wrong place and every start failed with "hApp bundle not found". It now
  falls back to the folder next to the app itself, and the log states
  plainly which path was used and why.

### Changed
- **App backups are easier to read and manage.** Your Data groups an app's
  backups by what they are (for example, one entry per conversation)
  instead of listing raw objects, the App Backups overview counts apps
  rather than objects, and exporting a single backup gives you readable
  content. Apps can save and retrieve backups under stable names with the
  data passed through byte-for-byte.

## [1.1.2] - 2026-07-24

### Changed
- **The Vault now sends less data home.** The monthly usage record for
  connected apps has been reduced to just two fields: which app and which
  month. The per-app analytics identifier, activity counts, and first/last
  seen timestamps no longer leave your device. This is enough for developer
  billing (which counts active connections) and nothing more. The
  "What the Vault Sends Home" page on docs.flowsta.com reflects the new
  payload exactly.

## [1.1.1] - 2026-07-15

### Added
- **Connected apps can publish signatures to Sign It.** When an app you have
  linked to your Vault signs a file (for example a chat transcript export),
  the signing dialog can now also publish that signature to Sign It, so
  anyone can verify the exact file at flowsta.com/sign-it. The dialog shows
  what is being signed and how many free signatures you have left, and
  nothing publishes without your approval.

## [1.1.0] - 2026-07-12

### Added
- **Single-app exports are restorable.** Per-app Export files now carry the
  raw backup bytes, and Restore from an Export recognizes them and restores
  that one app's backup - idempotently. Importing one previously reported
  "everything already here" without restoring anything.
- **Export and import narrate their progress.** A stage label and progress
  bar replace the bare "Exporting..." - including counts ("Restoring
  private records (12/40)") and an honest reason when waiting on the
  network.

### Changed
- **The save dialog opens instantly on export.** All gathering and writing
  now happens after you pick a location, on the Rust side - large exports
  no longer freeze the window or make the dialog take minutes to appear.
- **Exports wait for your signature history by default.** After a cold
  start the network can take a few minutes to warm up; the export now says
  so and keeps trying, with a "Finish without signatures" button if you'd
  rather not wait (they stay safe on the network either way).
- The import button says "Import Export File"; export failures now show on
  the page instead of only in the console; the export success message
  includes the file size.
- Installer metadata: the .deb/.rpm/MSI packages now carry a proper
  description.

### Fixed
- **Per-app Export saved nothing.** The button silently failed for every
  app since the sectioned export shape shipped.
- **Backup rotation can no longer silently delete a named backup** (such as
  an app's escrowed recovery key) while auto-timestamped snapshots exist -
  rotation now feeds on the timestamped ones first.
- "OAuth activity" records are labeled with correct casing on Your Data.

## [1.0.1] - 2026-07-10

### Fixed
- **Batch signing now stores image thumbnails.** Signing multiple files at
  once skipped thumbnail generation entirely, so batch-signed images showed
  a generic icon instead of a preview. Thumbnails are now generated during
  batch analysis and published after signing completes. (Images batch-signed
  on earlier versions can be given one via Edit thumbnail.)

### Changed
- Your Data: clearer wording on what your recovery phrase restores.

## [1.0.0] - 2026-07-10

**Your account lives in your Vault.** The 1.0 release brings the whole
journey together: your identity is created on your own device, works
everywhere, and keeps working even when the cloud doesn't.

### Your account, on your device
- **Create your free Flowsta account directly in Vault** - the
  recovery-phrase ceremony seeds your identity on your device, with a
  download-as-file option and a write-down check. No web signup, no
  passwords anywhere.
- **Upgrade an existing flowsta.com account** with your email and password
  or your recovery phrase alone - you choose whether to keep your existing
  phrase or create a fresh one. Your identity, username, and signatures
  stay exactly as they are, and old 2FA settings never block the move.
- **Existing Vaults upgrade in place** from a card on the Overview - your
  vault password and history are untouched, and the upgrade can't be
  interrupted by navigating away.

### Works even without Flowsta
- **Restore from your phrase with Flowsta's servers unreachable** - keys
  re-derive locally and the community network returns your public records.
- **Create a new identity offline**; your Flowsta account attaches when the
  servers are reachable.
- **Community rendezvous fallback** built in.

### Everyday
- **Starts at login** (toggle in Settings), living in the tray, locked,
  ready the moment a site needs it.
- **A live strength meter** guides every vault password, and weak or
  predictable passwords are no longer accepted.
- **Export everything, import it back** - one encrypted file restores your
  private data and your apps' backups; the Reset screen now explains
  exactly what the phrase restores and what the export restores.
- **Sign It from the web dashboard** routes through your Vault with
  per-signature approval - including while locked or still starting.
  Sponsored signing shows exactly whose quota pays.
- **One Connections page** - every app and site that can use your identity,
  with plain-language permissions and revoke in one place.
- **Your Data shows your @username beside your DID**, with a plain
  explanation of how the two relate.
- On Linux, the right-click "Sign It" entry no longer becomes the default
  opener for your files.

## [1.0.0-rc1] - 2026-07-09

Release candidate for 1.0. Everything from the 1.0.0 beta series - creating
and upgrading your account on your own device, working even when Flowsta is
unreachable, and Sign It from the web - brought together. Since the last
beta: the Start at Login control is tidied up, and the About screen reports
the correct network version and explains how your identity stays safe more
clearly.

## [1.0.0-beta5] - 2026-07-09

### New in this release
- **Start Flowsta Vault at login.** Vault now opens automatically in the
  background when you sign in to your computer, so it's ready the moment a
  Flowsta app or website needs it. It starts locked - nothing unlocks until
  you enter your password - and you can turn it off in Settings.
- **Stronger vault passwords.** When you create or change a vault password,
  a live strength meter guides you, and very weak or predictable passwords
  are no longer accepted.

### Fixes
- **A brand-new account shows its signatures list right away** instead of
  sitting on a loading spinner while it looked for accounts it never had.
- **Clearer Reset Vault warning** - it now explains that your recovery
  phrase restores your identity, while a data export (from Your Data) is
  what brings back your private data and your apps' backups.

## [1.0.0-beta4] - 2026-07-09

### Upgrading your account
- **The upgrade can't be interrupted by navigating away.** While your
  account is moving onto this device, Vault now shows a full-screen progress
  view so you stay with it until it finishes - previously, switching pages
  mid-upgrade could leave a confusing "sign in again" prompt afterwards
  (the move itself always completed correctly). If that state is ever
  reached, the message now says plainly that the account is already on this
  device and to reopen Vault.

## [1.0.0-beta3] - 2026-07-09

### Upgrading your account
- **2FA settings no longer block the upgrade.** Accounts that changed or
  reset their password after setting up two-factor auth held the old 2FA
  secret under an earlier password, which stopped the upgrade with a
  decryption error. The upgrade now completes and simply notes that the old
  2FA settings didn't carry over - approving sign-ins from your Vault
  replaces 2FA anyway.

### Linux
- **The "Sign It with Flowsta Vault" right-click entry no longer becomes the
  default for your files.** It stays available under "Open With," but Vault
  is no longer registered for the catch-all "unknown file" type or for
  source/config files, so double-clicking your files opens the app you
  expect. Updating clears the old association automatically.

## [1.0.0-beta2] - 2026-07-09

### Upgrading your account
- **Migrating with your email and password no longer asks for your recovery
  phrase.** After you sign in, you choose how to set up your phrase - enter
  one you already have, or create a fresh one on the spot. Your password
  already proves the account is yours, so having your old phrase in hand is
  never required to move your account onto this device.

## [1.0.0-beta1] - 2026-07-09

Your account lives in your Vault now. Existing vaults upgrade in place - your
data, identity, and Sign It history carry over.

### Your account, on your device
- **Create your Flowsta account directly in Vault.** The recovery-phrase
  ceremony seeds your identity on this device - with a download-as-file
  option and a write-down check. No web signup.
- **Upgrade an existing flowsta.com account** by signing in with your
  password - or with your recovery phrase alone, no password needed. Your
  personal data moves into an encrypted private space on this device, and
  sign-ins everywhere switch from your password to Vault approval. Your
  identity, username, and signatures stay exactly as they are.
- **Existing Vault installs upgrade from the dashboard.** If your account
  still lives on Flowsta's servers, an upgrade card appears on the Overview
  and moves it into your Vault in place - your vault password and history
  are untouched.

### Works even without Flowsta
- **Restore from your recovery phrase with Flowsta's servers unreachable.**
  Your keys re-derive locally, the community network returns your public
  records, and your account details reattach automatically when Flowsta is
  reachable again.
- **Create a new identity offline.** It joins the network and can act
  immediately; your Flowsta account attaches when the servers are reachable.
- **Community rendezvous fallback** is built in: if Flowsta's primary
  network door is down, Vault finds the network through community nodes.

### Your data
- **Export everything, import it back.** A single encrypted export of your
  records and backups; importing is safe to re-run and verifies itself.
- **Vault is your profile editor**: display name, picture, and your
  flowsta.com/username claim all live on the Overview's Public Profile card.
- **Change your vault password** - fully local, and safe for the network
  stack underneath.
- **Email stays yours.** Apps only receive your email address if you
  explicitly consent when connecting.

### Sign It
- **Everything works from flowsta.com too**: sign & publish, amend, revoke,
  and thumbnails on the web dashboard all route through your Vault, each
  with its own approval - including while the Vault is locked (it waits for
  your unlock) or still starting.
- **Sponsored signing**: when an app sponsors your signature from its
  organization's pool, the approval dialog says exactly whose quota pays.
- **Faster, steadier history views** - your own records paint immediately
  and never disappear behind a temporary read failure.

### Connections
- **One Connections page** - every app and website that can use your
  identity, with plain-language permissions and revoke in one place. The
  web dashboard shows the same registry, read-only.

### Under the hood
- Hardened the local bridge and approval windows.
- Signing credentials authorize once per session instead of on every call.
- Release downloads keep the SHA256SUMS verification file.

## [0.7.0] - 2026-06-14

A reliability and design release. Existing vaults upgrade in place - no migration.

### Apps & sign-in
- **Signing in to Flowsta apps is far more reliable.** The local connection apps
  use to talk to Vault now runs independently of Vault's own network activity,
  so it no longer stalls while Vault is busy right after you unlock. This also
  fixes a hang where signing in could get stuck after you approved it.
- **One approval instead of two** the first time an app both links your identity
  and signs you in: approving the link now also approves that sign-in for the
  session.
- **Locking Vault cleanly dismisses any open approval request** instead of
  leaving it waiting.

### Connected apps
- **The Overview's connected-apps list updates live.** When an app links or you
  revoke one, it appears or disappears immediately instead of only after you
  reload the page.

### Appearance
- **Refreshed look across the app.** Identities, Settings, Your Data, the
  dashboard, and Sign It now share one consistent surface style, with clearer
  depth between cards and backgrounds.
- **Sign It signature lists restyled** so each signature reads as its own card.

### Downloads
- **Release downloads include a SHA256SUMS file** so you can verify what you
  downloaded.

### Under the hood
- **More consistent installers.** The build toolchain is now pinned, so the
  Windows installer behaves the same from one release to the next.

## [0.6.1] - 2026-06-01

A polish release focused on the cross-app sign-in experience and Windows.
Existing vaults upgrade in place - no migration.

### Sign-in & Connected Apps
- The approval dialog **reliably comes to the front** when an app asks to
  connect - on macOS and Linux as well as Windows (previously it could open
  behind the app you were in).
- **Focus returns to the app you came from** after you approve or deny,
  instead of leaving you on the Vault window.
- **Connected Apps shows one entry per app.** An app installed on several
  devices (or reinstalled) no longer appears many times; revoking it unlinks
  all of that app's connections at once.

### Windows
- **No more stray console windows** from the bundled Holochain/lair processes
  - including when your default terminal is Windows Terminal.
- **Background processes shut down with the app** instead of being left
  running after you quit.

### Privacy
- **"Reset Vault" is now a true full erase** - it also clears connected-app
  links, granted permissions, and saved app backups, so resetting a device is
  a genuine clean slate. The confirmation spells out exactly what's removed;
  your identity and signatures still come back with your recovery phrase.

### Networking & developers
- Vault now presents the access credential the Flowsta network's bootstrap
  requires (gated since shortly after 0.6.0), keeping peer discovery working
  on the current network.
- **Data-export (CAL) support** for apps built on Vault, to help them meet
  Cryptographic Autonomy License obligations.

## [0.6.0] - 2026-05-24

The Holochain 0.6.1 / Iroh networking release. The peer-to-peer
transport moves from WebRTC to Iroh (kitsune2 0.4.1), matching the
upgraded Flowsta network. Existing vaults upgrade in place on first
launch - no migration, your data is read as-is. Sign It is now
available on Windows. The bulk of the release polishes the cold-start
experience: Vault now handles the multi-minute DHT warmup on a
returning agent's new device cleanly, without flashing partial counts
or losing thumbnails between refreshes.

### Holochain 0.6.1 / Iroh transport
- **Bundled conductor binary is now Holochain 0.6.1**, `holochain_client`
  0.8.1, kitsune2 0.4.1. lair-keystore unchanged (0.6.3).
- **Pre-0.6.0 Vaults use the older WebRTC transport** and can no
  longer gossip with the upgraded network. Updating to this build
  restores sync.
- **Update banner.** If the Flowsta network reports your Vault is
  below the minimum supported version, Vault shows a banner with an
  update link. The vault stays fully usable and your local data is
  always accessible - but you won't sync with the network until you
  update.

### Sign It
- **Sign It is now available on Windows.** Holochain 0.6.1 fixes the
  upstream WASM-compile crash that gated Sign It on Windows in 0.5.2.
  All three DNAs install cleanly on the first launch.
- **Edit Thumbnail button now shows on a freshly-signed entry**
  without requiring a refresh.
- **Sign It quota meter on the Sign It page** now correctly hits the
  production API. Previously a wiring bug had all five Sign It API
  calls reading `(window as any).__API_URL__`, which is always
  undefined - they fell back to a hard-coded staging URL, and the
  quota widget vanished when staging didn't have the production
  account's record.
- **Bundled signing-DNA is v1.4 only.** Vault no longer ships
  v1.0-v1.3. Those versions hold no real signing data (the per-user
  signing-cell architecture started at v1.4) and querying empty
  cells on cold start used to block the whole refresh round.
  Existing Vaults upgrading from earlier builds keep the four
  orphaned older cells in their conductor; the new code path
  ignores them.

### Cold-start sync - handles the DHT warmup cleanly
- **Two independent fetches for your signatures.** Your own
  signatures (local source-chain query) and your linked accounts'
  signatures (DHT-bound cross-agent query) run as separate calls
  in parallel, so the slower linked path never blocks the local one.
- **Never display a partial count.** The signatures tile stays in
  "Syncing - first load takes a few minutes" until both fetches
  authoritatively succeed (either with data or with a confirmed
  no-data answer). Previously a partial 4-of-6 could appear briefly
  while the second fetch was still in flight.
- **First-install cold sync is ~ 4-5 minutes**, then instant from
  cache on every subsequent unlock or app restart. Cache is keyed
  per agent and preserved across lock cycles, restarts, and even
  partial refreshes.
- **Cache never downgrades.** A refresh round that returns fewer
  signatures than the cache (linked-agent timeout, mid-refresh
  lock, cold-DHT cell readiness race) no longer wipes the cache -
  sigs the round missed are preserved.
- **Thumbnails and revocation status accumulate.** Per-sig
  enrichment is bounded at 15 s so the main sig query isn't blocked
  for minutes; any thumbnail or revocation entry that hasn't
  gossiped yet returns null this round but the cached value is
  preserved via a field-level merge. Subsequent refreshes pick up
  the data as gossip arrives.
- **Background retry every 30 s** while signatures haven't fully
  loaded, so a fresh install eventually fills in without user
  action.

### Refresh on demand
- **Window focus triggers a refresh.** Signing on flowsta.com or
  another linked device while Vault is open in the background now
  appears as soon as you bring Vault back to the foreground -
  subject to kitsune2 gossip latency for the new entry to reach
  your peers.

### Overview - Recent Activity feed
- **Unified Recent Activity** across signatures, backups, and
  linked apps, sorted in time order.
- **Sig timestamps display correctly.** Signature `signed_at` is
  committed in milliseconds by the signing DNA; backup + linked-app
  timestamps are in seconds. The shared `timeAgo` helper assumes
  seconds, so every signature row was reading "just now". Fixed.

### Reliability - Holochain integration
- **Conductor request timeout 60 s → 240 s** in the generated
  conductor config. Cold-DHT zome calls (`get_links`, `get`)
  routinely exceed a minute on first run waiting for peers to
  gossip data; the default 60 s budget was firing before the data
  arrived.
- **WebSocket request timeout 300 s** on the AppWebsocket used for
  the signatures fetch path, covering realistic cold-start DHT
  warmup.
- **Cell readiness budget 15 × 3 s = 45 s on unlock.** Cells
  routinely took ~21 s to come ready after the conductor restarted
  on some Windows machines, just past the previous 18 s budget.
  After the old budget elapsed, every signing-DNA auth-creds call
  returned `CellDisabled` and the round blanked to zero.
- **Auto-link race closed.** The linked-signatures fetch waits for
  the post-unlock auto-link to populate the cached web agent key
  before returning an authoritative empty - previously the
  conductor-ready event could fire the first refresh before
  auto-link finished, producing a false "no linked agents" reading.

## [0.5.3] - 2026-05-20

A Sign It feature release. Adds comments, amendments, edit history,
and several display refinements. Also includes a sizable UX pass on
the image cropper and a fix to Reset Vault that was preventing some
users from setting up a second identity on the same machine.

### Sign It - new metadata + edits
- **Comments on signatures.** Add a note (up to 280 characters) when
  signing. Visible inline on the signature card in Vault and on each
  signature's public page.
- **Amend a signature.** Edit the metadata of a published signature
  while keeping the original cryptographic record permanent on the
  public DHT. Open the `…` menu on any of your signatures, choose
  Amend, change what you need (license, AI declaration, commercial
  terms, contact preference, comment, thumbnail), and Vault publishes
  a new version linked to the original. Previous versions stay on
  the network for verifiers.
- **Edit history.** Each signature that has been amended shows an
  expandable history on its card. Open it to walk back through every
  revision and see what changed.
- **Expiry and tags shown.** Signatures created via the API or
  external tooling now display their expiry date as a badge and any
  tags as pills on the signature card. (Setting expiry/tags from the
  Vault signing form is on the roadmap.)
- **Cleaner signing form.** License, AI Generation, Commercial
  Licensing, AI Training, and Contact Preference now appear inline by
  default instead of behind a disclosure.

### Signature display polish
- **File-type pill on every signature.** A small badge (Image, Audio,
  Video, Document) appears next to the date in the signature metadata
  row, whether you uploaded a custom thumbnail or kept the default.
- **Small file-type icon overlay** on custom thumbnails, so the
  format is still visible at a glance.
- **License + AI badges** on the Overview's Recent Signatures view,
  matching the All Signatures listing.
- **Human-readable labels** for license and AI generation throughout
  ("MIT" instead of `Mit`, "AI-assisted" instead of `AiAssisted`,
  etc.).
- **Edit Thumbnail** is now available from the Recent Signatures view
  as well as from All Signatures.

### Image cropper UX (thumbnails + profile pictures)
- **Selection fills the image by default**, with a small margin so
  the resize handles are visible. The previous default left a
  noticeable gap on every upload.
- **Selection can't leave the image.** Dragging the crop rectangle
  toward an edge stops at the image bounds - no more selections that
  include empty / transparent space.
- **Zoom-out below fit is blocked**, eliminating the source of empty
  canvas corners. Zoom-in for precision crops still works.

### Reliability
- **Reset Vault now actually clears everything.** The previous
  behaviour deleted the encrypted vault file but left the local
  keystore and conductor data in place. On the next setup, the
  keystore retained the old encryption keys, producing repeated
  `Failed to connect to lair` errors and an unreachable conductor.
  Reset now stops all running processes and removes the keystore and
  conductor data alongside the vault file.
- **Signature cache is keyed per identity.** If you reset Vault and
  set up again as a different identity, you no longer see the
  previous identity's cached signatures briefly appear on the
  Overview or All Signatures pages.
- **Overview no longer flashes "0 signatures" on fresh unlocks.** The
  loading skeleton now stays visible until the post-unlock identity
  link completes, so the count goes straight from loading to the
  correct number.

## [0.5.2] - 2026-05-11

Stability and signing-history release. Adds reliability infrastructure
for the Holochain conductor (auto-restart, runtime watchdog, resilient
install/enable paths), bundles all five signing-DNA versions so a
fresh install shows full signature history end-to-end, hides both
Windows sidecar terminals, and gates Sign It on Windows behind a clear
placeholder pending upstream conductor fixes.

### Reliability infrastructure
- **Conductor auto-restart on first-install hiccups.** If the conductor
  errors during DNA install on a fresh data directory, vault restarts
  it once and warm-starts against the on-disk state. The user sees a
  brief "Finishing first-time setup..." and the vault comes up.
- **Runtime conductor watchdog.** Detects conductor-process exits
  during normal operation and restarts in-place using cached unlock
  credentials. The lair passphrase is held in a memory-locked,
  zeroed-on-drop buffer for the unlocked session and cleared on lock.
- **Resilient install / enable paths.** WS-reset errors during DNA
  install are caught, the call retried on a fresh connection, and
  long compiles tracked via `Child::try_wait()` so the inner retry
  bails fast when the conductor has actually exited.
- **App / cell normalisation pass.** A previous interrupted unlock
  that left an app `Disabled(NeverStarted)` is auto-recovered on the
  next unlock - no manual lock+unlock required.

### Sign It history
- **Bundles all five signing-DNA versions** (v1.0-v1.4) and
  back-installs the older ones on first launch so the user's full
  signature history is visible end-to-end on a fresh install. Linux
  + macOS only in this release; gated on Windows (see below).

### Windows
- **Both sidecar terminals hidden** (`lair-keystore.exe`,
  `holochain.exe`) via post-spawn `ShowWindow(SW_HIDE)` polling +
  conhost-parent tracking. Brief flicker may still be visible on
  the conductor; will be eliminated in a future release.
- **Sign It UI gated on Windows.** The page shows a clear placeholder
  message directing users to flowsta.com or other platforms. Other
  features (vault, identity, connected apps, backups) work normally.
  The Windows gate will be lifted in a future release.

### File-explorer integration
- Right-click label changed from *"Sign with Flowsta Vault"* to
  *"Sign It with Flowsta Vault"* on Linux + Windows.

### CI / build
- Pinned Windows builds to `windows-2022` runner image
  (`windows-latest` rolled to a VS 2026 image whose newer MSVC
  headers broke `aws-lc-sys` C11 atomics).
- Skip MSI bundle on pre-release tags (Tauri's MSI bundler requires
  numeric-only pre-release identifiers; NSIS has no such restriction
  and is what end users install).
- Mark pre-release tags as GitHub pre-releases so they don't take
  over the "Latest" slot.
- Bundle-sync check (`scripts/check-bundle-sync.sh`) regex updated
  to allow digits in `BUNDLED_*_HAPP_FILE` constant names.

## [0.5.1] - 2026-05-05

### Windows: fresh installs failed during signing DNA setup

A reported regression in v0.5.0: fresh installs on Windows failed with
**"DNA installation failed: Failed to install signing DNA: Websocket error:
Websocket closed: ConnectionClosed"**, leaving the conductor in an HC Error
state. Existing installs that already had DNAs installed weren't affected.

Root cause: v0.5.0 set `CREATE_NO_WINDOW` on the Windows spawn flags for
`lair-keystore.exe` and `holochain.exe` to hide their terminal windows.
That flag also prevents Windows from allocating a console handle for the
child process. During signing-DNA WASM compilation (the largest of the three
bundled DNAs), `holochain.exe`'s LLVM/cranelift stdio path dereferenced the
null console handle and crashed with `0xc0000005` access violation in
`MSVCP140.dll`. Private + identity DNAs were small enough to install via a
code path that didn't touch the affected stdio.

Reverted to the v0.4.2 behaviour: terminal windows are visible again on
Windows, but installs work reliably. A proper fix using `STARTUPINFO` with
`STARTF_USESHOWWINDOW + SW_HIDE` (which hides the window without preventing
console allocation) is scheduled for a future release.

## [0.5.0] - 2026-05-05

### Sign with Flowsta Vault from your file manager
- Right-click any file in your operating system's file manager and choose **"Sign with Flowsta Vault"** to send it straight to the Sign It page. Multi-select sends the whole batch at once. If Vault isn't open, it launches; if it's locked, the file is queued and signed after you unlock.
- Linux: ships a `.desktop` entry with a broad MIME-type list - appears in Nautilus / Dolphin / Thunar's "Open With" menus.
- Windows: NSIS installer registers an HKCU registry entry, so the menu item appears for any file. Per-user install means no admin prompt. On Windows 11 the entry lives under "Show more options".
- macOS: `Info.plist` declares Vault as an "Open With" handler for any file via `LSHandlerRank=Alternate` - never overrides your default opener for any file type.

### Sign It UX overhaul
- The Sign It signature list, Overview signature count, and All Signatures page are now backed by a single shared store. Navigating between the three pages no longer triggers fresh fetches, and the list survives lock/unlock so the app reopens instantly with your last-known signatures.
- New **Signatures** tile on the Overview page with a count of your active signatures, replacing the redundant "Web Account" tile (linking is implicit).
- The "Loading signatures…" indicator now rotates through informative messages while the conductor warms up so the wait doesn't feel stuck.

### Sign large files (up to 10 GB), with progress and cancel
- Files up to 10 GB can now be signed. Anything over 50 MB shows a progress bar with a Cancel button while hashing.
- Files larger than 500 MB skip the in-memory hidden-content scan with a clear explanation - the hash and signature are unaffected. Files over 10 GB are rejected with a clear message.
- Heavy file operations (hash, integrity analysis, perceptual hash, thumbnail) now run on a background thread so the UI stays responsive on low-resource systems. Previous versions could freeze the window on multi-GB hashes; the OS would mark the app "not responding".

### Faster signatures load on cold start
- The signatures fetch now queries all installed signing DNA versions in parallel, with per-signature revocation + thumbnail lookups also running concurrently. On a cold conductor this drops the load from roughly 3 minutes to 30-60 seconds; on a warm conductor it's typically under 2 seconds.
- A pending-refresh dedup pattern collapses duplicate fetches: if a refresh is requested while one is already in flight, a single follow-up runs after the current one finishes, instead of two parallel calls each doing the full work.

### Hide background terminal windows on Windows
- On Windows, the bundled `lair-keystore.exe` and `holochain.exe` no longer pop up console windows when Vault starts. The `tie_to_parent()` helper now applies `CREATE_NO_WINDOW` for sidecar process spawns.

### Linux: AppImage dropped from release artifacts
- The AppImage hit two separate failure modes in the wild - a WebKit GTK input-rendering glitch on some setups, and a `lair-keystore` TLS handshake hang on a fresh setup that we reproduced locally. Both stem from AppImage's bundled-libs runtime environment differing from the system libs the `.deb` uses, and both would need multi-day work to fix properly.
- The `.deb` is now the only Linux release artifact. Most Debian and Ubuntu users can install it directly; users on other distros can convert with `alien` or wait for a future Flatpak / Snap target.

### Lair-keystore connect now fails fast instead of hanging
- The `connect_to_lair` IPC handshake is now wrapped in a 30-second timeout. If the handshake hangs (e.g., a runtime-library mismatch between our embedded `lair_keystore_api` and the bundled `lair-keystore` binary), users get a clear error message suggesting a reinstall, instead of an indefinite spinner.

### Other fixes
- The sidebar Lock Vault button and status indicators are no longer hidden on long pages (Your Data, Settings). The dashboard wrapper now uses `h-screen` + `min-h-0` on the inner row so `<main>` scrolls internally instead of expanding the whole document.
- `.env.staging` and other per-environment env files are now ignored by `.gitignore`. Only `.env.example` should be tracked.

## [0.4.2] - 2026-04-24

### First-launch DNA installation
- **Linux**: fresh installs of v0.4.0 / v0.4.1 hit `DNA installation failed: Identity hApp bundle not found at .../flowsta_identity_v1_4_happ.happ` because the bundled hApp resources were stuck on older versions (v1.3 identity / v1.10 private / v1.1 signing) while the code was looking for v1.4 / v1.11 / v1.4. The bundle now ships the matching files. Existing installs whose conductor managed to download the newer DNAs in the background were unaffected; clean installs were broken until now.
- **Windows**: Holochain conductor failed on first launch with `did not find expected hexadecimal number at line 1 column 22, while parsing a quoted scalar`. The auto-generated `conductor-config.yaml` wrote `data_root_path` as a double-quoted YAML string, so the leading `\U` of `C:\Users\...` was interpreted as a Unicode escape. Switched to single-quoted YAML strings (which don't interpret escapes) for the path values.

## [0.4.1] - 2026-04-23

### Child-process cleanup
- On Linux, `lair-keystore` and the `holochain` conductor are now tied to the parent vault's lifetime via `PR_SET_PDEATHSIG`. They get `SIGTERM` automatically if the vault dies for any reason - crash, OOM kill, force-quit, `dpkg` upgrade, or `tauri dev` reload. This eliminates the "All Admin WS ports are unavailable" error on the next launch caused by stale child processes holding ports.
- `SIGTERM` and `SIGINT` (Ctrl+C, system shutdown) now route through `app.exit()` so the existing graceful-shutdown path runs instead of the kernel killing us mid-operation.
- macOS and Windows still rely on the existing graceful-exit path; equivalent kernel-level guarantees are planned for a follow-up.

## [0.4.0] - 2026-04-23

### Windows code signing
- Windows installers (`.exe` and `.msi`) and bundled binaries are now signed with the FLOWSTA SSL.com OV code-signing certificate.
- SmartScreen will still show "Windows protected your PC" until the certificate accumulates download reputation, but the signature is valid, the publisher displays as **FLOWSTA**, and antivirus tools will see a verified chain.
- Signatures include an RFC 3161 timestamp, so installers stay verifiable beyond the certificate's expiry.

### Recovery phrase verification fix
- Setting up a fresh vault from a recovery phrase no longer fails with **"This phrase doesn't match the account for ..."**. The check was comparing the agent key from `/auth/login` against the agent key from `/auth/agent-key-by-lookup-hash` as raw strings, but those endpoints return the same key in two different encodings. The vault now decodes both sides to bytes before comparing.

## [0.3.0] - 2026-04-15

### Sign It is production-ready
- Signing DNA v1.4 with cross-conductor thumbnail editing.
- Phase 8 usage quotas with offline cache and sync on window focus.
- Signature revocation.
- Each sign syncs to the server immediately so the dashboard reflects vault activity without a manual refresh.

### Improved agent linking
- Auto-link on unlock now uses the linked web agent key.
- Fixed multi-version cross-cell `linked_agents` query and action hash deserialization.
- Fixed `CellDisabled`-on-restart race - apps are always enabled at startup.
- Thumbnail editing UX improvements.

### DNA update reliability
- The DNA updater now pulls the agent key from lair rather than from the stored `VaultConfig`. This fixes private DNA v1.11 installation for vaults whose stored agent key drifted from the key actually held by lair.

### Security
- IPC `/sign` and `/backup/*` now require the caller to be a linked app with matching `client_id`. Closes forge-signature and backup IDOR pre-launch.

### Image cropping (profile pictures + Sign It thumbnails)
- Shared `ImageCropper` component with proper aspect ratio, race-free initial crop, and modal-fit sizing.
- No more letterbox around edge-to-edge images.
- "Save" without adjusting the selection now produces a correctly framed output.

### Platform notes
- **Windows binaries in this release are unsigned.** On launch, Windows SmartScreen will show a "Windows protected your PC" warning and list the publisher as unknown. Click **More info → Run anyway** to install. Code signing is planned for v0.4.0 once the certificate is issued.
- **macOS** binaries are signed and notarized.
- **Linux** `.AppImage` and `.deb` as usual.

## [0.2.0] - 2026-03-30

- Version bump and internal improvements.

## [0.1.0] - 2026-03-29

- Initial release.
