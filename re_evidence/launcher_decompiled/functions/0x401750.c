// rea decompile_all
// name: FUN_00401750
// address: 0x401750
// body: available
// range: 0x401750-0x40180d inclusive
// range: 0x401810-0x401865 inclusive
// range: 0x401870-0x4018a6 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; A terminal call in this function targets a callee that Ghidra's Non-Returning Functions - Discovered analyzer inferred cannot return, so Ghidra excluded that call's fall-through from the analyzed body and from the pseudocode and facts derived from it. If the callee returns, code reachable only through that fall-through is missing from this result. To compare, analyze a fresh import with REA_GHIDRA_DISABLED_ANALYZERS='Non-Returning Functions - Discovered'.; Ghidra Listing reports a terminal call at 0x401861 to 0x401700 FUN_00401700 (external=false, thunk=false, hasNoReturn=true); fallthrough is excluded by Ghidra's flow model. Ghidra's Non-Returning Functions - Discovered analyzer bookmarked this callee as a non-returning function it found; the flag is an analysis inference, not an independent verification that the callee cannot return.; Ghidra Listing reports a terminal call at 0x401892 to 0x401700 FUN_00401700 (external=false, thunk=false, hasNoReturn=true); fallthrough is excluded by Ghidra's flow model. Ghidra's Non-Returning Functions - Discovered analyzer bookmarked this callee as a non-returning function it found; the flag is an analysis inference, not an independent verification that the callee cannot return.; Ghidra Listing reports a terminal call at 0x4018a2 to 0x401700 FUN_00401700 (external=false, thunk=false, hasNoReturn=true); fallthrough is excluded by Ghidra's flow model. Ghidra's Non-Returning Functions - Discovered analyzer bookmarked this callee as a non-returning function it found; the flag is an analysis inference, not an independent verification that the callee cannot return.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump
// limitations_truncated: true; decompile-index.json keeps the complete list
// pseudocode: provider-specific; not original source


void FUN_00401750(void)

{
  uint in_EAX;
  int iVar1;
  IMAGE_SECTION_HEADER *pIVar2;
  undefined4 *puVar3;
  LPCVOID lpAddress;
  SIZE_T SVar4;
  DWORD DVar5;
  BOOL BVar6;
  uint *puVar7;
  int iVar8;
  PDWORD lpflOldProtect;
  _MEMORY_BASIC_INFORMATION local_28;
  
  if (DAT_0043b048 < 1) {
    iVar8 = 0;
  }
  else {
    puVar7 = (uint *)(DAT_0043b04c + 0xc);
    iVar1 = 0;
    do {
      if ((*puVar7 <= in_EAX) && (in_EAX < *puVar7 + *(int *)(puVar7[1] + 8))) {
        return;
      }
      iVar1 = iVar1 + 1;
      puVar7 = puVar7 + 5;
      iVar8 = DAT_0043b048;
    } while (iVar1 != DAT_0043b048);
  }
  pIVar2 = FUN_004023a0(in_EAX);
  if (pIVar2 == (IMAGE_SECTION_HEADER *)0x0) {
                    /* WARNING: Subroutine does not return */
    FUN_00401700("Address %p has no image-section",(char)in_EAX);
  }
  iVar8 = iVar8 * 0x14;
  puVar3 = (undefined4 *)(DAT_0043b04c + iVar8);
  puVar3[4] = pIVar2;
  *puVar3 = 0;
  iVar1 = FUN_004024f0();
  lpAddress = (LPCVOID)(iVar1 + pIVar2->VirtualAddress);
  *(LPCVOID *)(DAT_0043b04c + 0xc + iVar8) = lpAddress;
  SVar4 = VirtualQuery(lpAddress,&local_28,0x1c);
  if (SVar4 == 0) {
                    /* WARNING: Subroutine does not return */
    FUN_00401700("  VirtualQuery failed for %d bytes at address %p",
                 (char)(pIVar2->Misc).PhysicalAddress);
  }
  if (((local_28.Protect - 4 & 0xfffffffb) != 0) && ((local_28.Protect - 0x40 & 0xffffffbf) != 0)) {
    DVar5 = 0x40;
    if (local_28.Protect == 2) {
      DVar5 = 4;
    }
    lpflOldProtect = (PDWORD)(iVar8 + DAT_0043b04c);
    lpflOldProtect[2] = local_28.RegionSize;
    lpflOldProtect[1] = (DWORD)local_28.BaseAddress;
    BVar6 = VirtualProtect(local_28.BaseAddress,local_28.RegionSize,DVar5,lpflOldProtect);
    if (BVar6 == 0) {
      DVar5 = GetLastError();
                    /* WARNING: Subroutine does not return */
      FUN_00401700("  VirtualProtect failed with code 0x%x",(char)DVar5);
    }
  }
  DAT_0043b048 = DAT_0043b048 + 1;
  return;
}

