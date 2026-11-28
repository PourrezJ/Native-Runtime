# B-11 shapes, read by lane B (to be validated by lane X)

How these were read:
- Each slot's forwarder (SYSTEM-SLOTS.md) was decompiled on GhidraMCP 8091, read-only.
- "args" are the arguments the forwarder passes to vtbl[slot](this, ...), not counting this.
- Each name comes from the GDK header order plus the game's own call sites (get_xrefs_to on the forwarder, then the caller decompiled).
- The answers are in lane/b-mem, each marked "exe: read by lane B, to be validated (B-11)".

## XStore 0dd112ac/b09d803c (and 2d42fea5 for 71/72)
| slot | args | name (as read) | our answer |
|---|---|---|---|
| 33 | 3 (ctx, storeId, block) | QueryConsumableBalanceRemainingAsync | S_OK; block S_OK, quantity 0 |
| 34 | 2 (block, &result) | ...Result | S_OK, {quantity 0} |
| 35 | 5 (ctx, storeId, qty, &trackingId, block) | ReportConsumableFulfillmentAsync | begin S_OK; block fails offline |
| 37 / 40 | 4 (ctx, ticket, publisherUserId, block) | GetUserCollectionsIdAsync / GetUserPurchaseIdAsync | S_OK; block S_OK, "" |
| 38 / 41 | 2 (block, &size) | ...ResultSize | S_OK, 1 |
| 39 / 42 | 3 (block, size, buffer) | ...Result | S_OK, "" |
| 49 | 5 (ctx, storeId, name, json, block) | ShowPurchaseUIAsync | begin S_OK; block E_ABORT (dismissed) |
| 53 | 6 (ctx, token, ids, count, noCsv, block) | ShowRedeemTokenUIAsync | begin S_OK; block E_ABORT |
| 75 | 3 (ctx, storeId, block) | ShowProductPageUIAsync | begin S_OK; block E_ABORT |
| 60 / 62 | 4 (ctx, ids, count, block) | DownloadAndInstallPackageUpdatesAsync / DownloadAndInstallPackagesAsync | S_OK; nothing to do |
| 61 | 1 (block) | DownloadAndInstallPackageUpdatesResult | S_OK |
| 63 | 2 (block, &count) | DownloadAndInstallPackagesResultCount | S_OK, 0 |
| 64 | 3 (block, count, ids) | DownloadAndInstallPackagesResult | S_OK |
| 65 | 3 (storeId, size 0x21, buffer) | QueryPackageIdentifier | S_OK, this install's id |
| 66 / 68 | 5 (handle, queue, ctx, cb, &token) | RegisterGameLicenseChanged / RegisterPackageLicenseLost | S_OK, token (never called) |
| 67 / 69 | 3 (handle, token, wait) -> bool | the unregisters | true |
| 71 | 3 (ctx, storeId, block) | AcquireLicenseForDurablesAsync | S_OK; block S_OK, a license |
| 72 | 2 (block, &license) | ...Result | S_OK |

## XPackage af406016/0b9d556e: a complete install (slot 4 stays false by decision)
| slot | args | name (as read) | evidence | our answer |
|---|---|---|---|---|
| 3 | 2 (size 0x21, buffer) | GetCurrentProcessPackageIdentifier | FUN_142237720, FUN_141ce6e20 | "<title>_pc" |
| 5 | 6 (id, count, selectors, ms, queue, &monitor) | CreateInstallationMonitor | FUN_141ce6e20 | S_OK, a monitor |
| 6 / 26 | 1, void | CloseInstallationMonitorHandle / CloseMountHandle | | nothing |
| 7 | 2 (monitor, &progress), void | GetInstallationProgress | | completed, launchable |
| 9 | 4 (monitor, ctx, cb, &token) | RegisterInstallationProgressChanged | FUN_141ce6e20, FUN_14293bd10 | S_OK, token |
| 12 | 4 (id, 1, selector, &availability) | FindChunkAvailability | FUN_1422377e0, FUN_14293b470 | Ready (0) |
| 14 | 3 (id, count, selectors) | ChangeChunkInstallOrder | | S_OK |
| 16 | 6 (id, count, selectors, ms, suppressUi, block) | InstallChunksAsync | FUN_14293bb80 | S_OK, block S_OK |
| 17 | 2 (block, &monitor) | InstallChunksResult | FUN_14293bd10 (then slot 9) | S_OK, a monitor |
| 18 | 5 (id, count, selectors, &bytes, &showUi) | EstimateDownloadSize | FUN_14293aea0, FUN_14293bb80 | 0, false |
| 19 | 3 (id, 1, selector) | called only when slot 12 says Ready (FUN_14293b470): uninstall of those chunks, inferred | | S_OK |
| 25 | 3 (mount, 0x100, path) | GetMountPath | FUN_142932560 strips a trailing separator | G:\ |
| 37 | 2 (id, block) | MountWithUiAsync | FUN_142932770: allocates a 0x38 block, waits with XAsyncGetStatus(block, 1), then calls 38 | S_OK |
| 38 | 2 (block, &mount) | MountWithUiResult | same | S_OK, a mount |
| 34 | 1 -> byte | unknown (FUN_142935a40 returns it) | | not written (the gathering run catches it) |

## XNetworking 37e56907/bf2346b2
| slot | args | name (as read) | evidence | our answer |
|---|---|---|---|---|
| 3 | 1 (&u16) | QueryPreferredLocalUdpMultiplayerPort | FUN_141ddac00 stores the u16 | 3074 |
| 4 | 1 (block) | QueryPreferredLocalUdpMultiplayerPortAsync | | S_OK, 3074 |
| 5 | 2 (block, &port) | ...Result | | S_OK |
| 8 | 2 (url, block) | QuerySecurityInformationForUrlAsync | FUN_1441e1860 | S_OK |
| 9 | 2 (block, &size) | ...ResultSize | FUN_1441e15d0 | 16 |
| 10 | 5 (block, size, &used, buffer, &info) | ...Result | FUN_1441e15d0 | TLS 1.2+1.3, no validation entries |
| 14 | 2 (request, chain) | VerifyServerCertificates | FUN_1441e0bd0 closes the WinHTTP request on failure | S_OK (WinHTTP validated the chain) |

## Single interfaces
| interface | slot | args | name (as read) | evidence | our answer |
|---|---|---|---|---|---|
| 8836fe87 | 3 | 1 (feature) -> bool | XGameRuntimeIsFeatureAvailable | called with 10 and 0x14 | true for 0..=21 |
| bbfbdcc7 | 3 | 6 | XGameEventWrite | result ignored | S_OK, dropped |
| 41a4e10c | 5 | 1 (&info) | XPersistentLocalStorageGetSpaceInfo | FUN_1428d2200 compares info[0] with its write size | the disk's free and total bytes |
| 1b339674 | 4 / 5 | 1 (&handle) / 1, void | a handle the game keeps at +0x4a8 while a video plays, and its close | FUN_1423541d0, FUN_142354240 | S_OK, handle / nothing |
| AcpHal object | 5 | release-path call, result ignored | | FUN_1443ae840 (lane X) | 0 |
| xmem | XMemVirtualQuery | (addr, info, len) | VirtualQuery's shape, inferred from the name | imported by XboxBvhBuilder.dll | Windows' VirtualQuery |

## Written in the second pass (c.f. lane X's answers/B-11.md)
| interface | slot | shape | reading | our answer |
|---|---|---|---|---|
| b884675d | 3 | (out) -> out, a 0x90-byte struct | XSystemGetAnalyticsInfo. FUN_1455fde00 copies 0x12 u64 and sends "xbox.os.version" from +0 and "xbox.os.host_version" from +8. In FUN_142478440 the code is `0xa000065f4259b < version`, so a NEWER version (not a lower one, as X-602 says) sets 0x14765a6d9 and calls device slot 49 (0x11f, 1). | 10.0.26100.9627 for both, so slot 49 is not asked (a forced gap, named); family "Windows.Xbox", form "Xbox Series X" |
| 1b339674 | 3 | (user handle, &out) | FUN_143daed40: a failure goes to FUN_1457d1ec0, which does not return | S_OK, a handle |
| XPackage | 34 | (package id string) -> bool | FUN_1429355b0: 0 sends the game to its finished path (progress callback 1.0, state 4). The GDK order gives XPackageUninstallPackage | false |
| 22e672d7 | 5 | (user, 252-byte status) | FUN_14223c9b0 keeps only the state: 0 ok, 3 for 0x82323002, 1 for other failures. The buffer is freed unread | S_OK |
| eaf669df | 7, 8, 17, 18, 19 | per lane X §4 | the begins 7 (FUN_143daf310) and 17 (FUN_143daeaa0, FUN_1443a2800) fail into the game's own logged path, which returns 0 or sets state 3. 8/18/19 are their results | 0x80070032 (not supported); the results are never reached |

## Not written (first pass; all are written now, see above)
- 1b339674 slot 3 (handle, out at +0x130): the result is tested.
- b884675d slot 3: returns a struct by value.
  - The game reads a packed version from it and compares it with 0xa000065f4259b, i.e. 10.0.26100.9627. If the version is newer, it turns on device feature 0x11f (FUN_142478440).
  - It is also sent as "xbox.device_type" telemetry.
  - Lane X: is this the OS version (XSystemGetAnalyticsInfo-like), and which version should a console of this build report?
- 22e672d7 slot 5 (u64 from FUN_1422110f0, 252-byte buffer): stored.
- eaf669df slots 7, 8, 17, 18, 19: an async API with ResultSize/Result pairs (17 takes 6 args: buffers at +0x136 and +0x236, an out at +0x36, 0x400). Not named.
