// rea decompile_all
// name: FUN_004148a0
// address: 0x4148a0
// body: available
// range: 0x4148a0-0x41492b inclusive
// range: 0x414930-0x4149ac inclusive
// range: 0x4149b0-0x414a11 inclusive
// range: 0x414a18-0x414a23 inclusive
// range: 0x414a28-0x414a73 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Ghidra Listing reports a terminal call at 0x4149a8 to 0x413a00 FUN_00413a00 (external=false, thunk=false, hasNoReturn=false); fallthrough is excluded by Ghidra's flow model. The reason for the terminal flow is not established by this observation.; Ghidra Listing reports a terminal call at 0x414a1f to 0x413a00 FUN_00413a00 (external=false, thunk=false, hasNoReturn=false); fallthrough is excluded by Ghidra's flow model. The reason for the terminal flow is not established by this observation.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


void __cdecl FUN_004148a0(undefined4 *param_1)

{
  size_t _Size;
  size_t *_Memory;
  int iVar1;
  uint uVar2;
  size_t _Size_00;
  uint uVar3;
  
  if (DAT_004171cc != 0) {
    FUN_00413a00(param_1);
    return;
  }
  _Size = param_1[1];
  EnterCriticalSection((LPCRITICAL_SECTION)&DAT_00417330);
  uVar3 = DAT_004177e0;
  if (DAT_004177e0 == 0) {
    _Size_00 = _Size + 4;
    _Memory = malloc(_Size_00);
    if (_Memory == (size_t *)0x0) goto LAB_00414a61;
    *_Memory = _Size;
  }
  else {
    _Size_00 = _Size + 8;
    _Memory = malloc(_Size_00);
    if (_Memory == (size_t *)0x0) {
LAB_00414a61:
      LeaveCriticalSection((LPCRITICAL_SECTION)&DAT_00417330);
      goto LAB_0041498d;
    }
    uVar3 = FUN_00413240((uint *)*param_1,_Size,uVar3);
    uVar2 = _Size + 4 ^ DAT_004177e0;
    uVar3 = uVar3 ^ DAT_004177e0;
    DAT_004177e0 = DAT_004177e0 + 0x1473f19;
    *_Memory = uVar2 ^ 0xf834a608;
    *(uint *)((int)_Memory + _Size + 4) = uVar3 ^ 0xc9f84a90;
    if (DAT_004177e0 == 0) {
      DAT_004177e0 = 1;
    }
  }
  memcpy(_Memory + 1,(void *)*param_1,_Size);
  if (_Size_00 != 0) {
    uVar3 = 0;
    do {
      iVar1 = send(DAT_004171c8,(char *)((int)_Memory + uVar3),_Size_00 - uVar3,0);
      if (iVar1 < 1) {
        iVar1 = 0;
        LOCK();
        if (DAT_004171cc == 0) {
          DAT_004171cc = 1;
        }
        else {
          iVar1 = DAT_004171cc;
        }
        UNLOCK();
        if (iVar1 == 0) {
          shutdown(DAT_004171c8,2);
          closesocket(DAT_004171c8);
          DAT_004171c8 = 0xffffffff;
        }
        break;
      }
      uVar3 = uVar3 + iVar1;
    } while (uVar3 < _Size_00);
  }
  LeaveCriticalSection((LPCRITICAL_SECTION)&DAT_00417330);
  free(_Memory);
LAB_0041498d:
  FUN_00413a00(param_1);
  return;
}

