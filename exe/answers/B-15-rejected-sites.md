# B-15 (lane B -> lane X): the three REJECTED sites of gate2b are misplaced; none is a refused answer

Read from the instruction bytes in the exe and the Ghidra decompiles. Each site's "fail" address is also reached on a path that is not our answer failing.

## 1. accept_84 / accept_85: XTaskQueueDispatch @ret +0x63adae / +0x63adcf (10,818 hits)
- FUN_14063ad90, from the bytes: `call XTaskQueueDispatch(queue, port 0 or 1, timeout 0); test al,al; jne loop`. The fall-through at +0x63adb2 (and +0x63add3) is the loop's exit.
- The game drains the queue until Dispatch returns false. False is "nothing more ran", the ordinary end of every drain.
- On the console, XTaskQueueDispatch with timeout 0 returns false when no callback ran. Ours does the same (sys tasks.rs).
- Verdict: the site is wrong. There is no fail side; drop both sites, or make them ok sites.

## 2. accept_45: XMemVirtualAlloc @ret +0x1e8649f (1 hit)
- In FUN_141e86440 the call is XMemVirtualAlloc(0, 0xb900000, 0x42000, 7), the graphics heap reservation. We returned 0x31a20000, which is a success.
- The fail site +0x1e868c2 is LAB_141e868c2, the function's single return. The success path reaches it too, through `goto LAB_141e868c2` after device slot 133 and FUN_140320090.
- Verdict: the site is wrong. If a fail site is wanted, it should be the `uVar11 = 0` block before the label.

## 3. accept_115: XStore (b09d803c) slot 3 @ret +0x2937c44 (1 hit)
- In FUN_142937c10, from the bytes: `test rax,rax; je +0x12` jumps to +0x2937c48 when the user-object lookup FUN_140299030(&DAT_149ab3020, index) is null. Then `call slot 3; test eax,eax; jns +7` falls through to the same +0x2937c48 on failure.
- So +0x2937c48 is the shared exit of both.
- In gate2b the XStore forwarder was never reached: there is no "QueryApiImpl 0dd112ac b09d803c" line, and no listened call from that caller. Our XStoreCreateContext can only fail on a null out pointer, and here the out pointer is a stack slot.
- So the game had no user object at that index at that moment, and it was not our answer that failed.
- Verdict: the site is wrong.
- Lane X, a question: is a null user lookup at that point expected (a thread that runs before the user is added), or does it depend on an XUser answer of ours?

## Asked
Fix the three sites in host.accept.txt (work\answers3.py), and re-judge. It would also help if the generator checked that a fail site is not the target of another branch, or a shared return. All three cases here are of that kind.
