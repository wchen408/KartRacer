// rea decompile_all
// name: FUN_00410550
// address: 0x410550
// body: available
// range: 0x410550-0x410605 inclusive
// range: 0x410610-0x410697 inclusive
// range: 0x4106a0-0x4106d4 inclusive
// range: 0x4106d8-0x410747 inclusive
// range: 0x410750-0x410766 inclusive
// range: 0x410770-0x41078a inclusive
// range: 0x410790-0x4107ab inclusive
// range: 0x4107b0-0x4107c6 inclusive
// range: 0x4107d0-0x4107fb inclusive
// range: 0x410800-0x410827 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


undefined8 __cdecl FUN_00410550(char *param_1,undefined4 *param_2,uint param_3)

{
  char cVar1;
  ulonglong uVar2;
  int iVar3;
  int *piVar4;
  uint uVar5;
  uint uVar6;
  uint uVar7;
  uint uVar8;
  bool bVar9;
  longlong lVar10;
  char *local_14;
  
  if (param_2 != (undefined4 *)0x0) {
    *param_2 = param_1;
  }
  if ((param_3 == 1) || (0x24 < param_3)) {
    piVar4 = _errno();
    *piVar4 = 0x21;
  }
  else {
    while (iVar3 = isspace((int)*param_1), iVar3 != 0) {
      param_1 = param_1 + 1;
    }
    cVar1 = *param_1;
    iVar3 = (int)cVar1;
    if ((iVar3 - 0x2bU & 0xfd) == 0) {
      iVar3 = (int)param_1[1];
      param_1 = param_1 + 1;
    }
    if (param_3 == 0) {
      param_3 = 10;
      if ((char)iVar3 == '0') {
        if ((param_1[1] & 0xdfU) == 0x58) goto LAB_004106c2;
        param_3 = 8;
      }
    }
    else if (((param_3 == 0x10) && ((char)iVar3 == '0')) && ((param_1[1] & 0xdfU) == 0x58)) {
LAB_004106c2:
      iVar3 = (int)param_1[2];
      param_3 = 0x10;
      param_1 = param_1 + 2;
    }
    iVar3 = isdigit(iVar3);
    if (iVar3 == 0) {
      iVar3 = isupper((int)*param_1);
      if (iVar3 == 0) {
        iVar3 = islower((int)*param_1);
        if (iVar3 == 0) goto LAB_0041075b;
        uVar5 = (int)*param_1 - 0x57;
      }
      else {
        uVar5 = (int)*param_1 - 0x37;
      }
    }
    else {
      uVar5 = (int)*param_1 - 0x30;
    }
    if (uVar5 < param_3) {
      uVar7 = (int)uVar5 >> 0x1f;
      bVar9 = false;
      do {
        local_14 = param_1 + 1;
        iVar3 = isdigit((int)*local_14);
        if (iVar3 == 0) {
          iVar3 = isupper((int)*local_14);
          if (iVar3 == 0) {
            iVar3 = islower((int)*local_14);
            if (iVar3 == 0) goto LAB_00410700;
            uVar8 = (int)*local_14 - 0x57;
          }
          else {
            uVar8 = (int)*local_14 - 0x37;
          }
        }
        else {
          uVar8 = (int)*local_14 - 0x30;
        }
        if (param_3 <= uVar8) goto LAB_00410700;
        lVar10 = FUN_00411220(0xffffffff,0x7fffffff,param_3,(int)param_3 >> 0x1f);
        uVar6 = (uint)((ulonglong)(lVar10 + 2) >> 0x20);
        if (uVar6 < uVar7 || uVar6 - uVar7 < (uint)((uint)(lVar10 + 2) < uVar5)) {
          bVar9 = true;
        }
        else {
          iVar3 = ((int)param_3 >> 0x1f) * uVar5;
          uVar2 = (ulonglong)uVar5;
          uVar6 = (uint)(uVar2 * param_3);
          uVar5 = uVar8 + uVar6;
          uVar7 = ((int)uVar8 >> 0x1f) + (int)(uVar2 * param_3 >> 0x20) + iVar3 + param_3 * uVar7 +
                  (uint)CARRY4(uVar8,uVar6);
        }
        param_1 = local_14;
      } while( true );
    }
  }
LAB_0041075b:
  uVar5 = 0;
  uVar7 = 0;
LAB_0041075f:
  return CONCAT44(uVar7,uVar5);
LAB_00410700:
  if (param_2 != (undefined4 *)0x0) {
    *param_2 = local_14;
  }
  if (cVar1 == '-') {
    if ((0x80000000 < uVar7 || 0x80000000 - uVar7 < (uint)(uVar5 != 0)) || (bVar9)) {
      piVar4 = _errno();
      uVar7 = 0x80000000;
      *piVar4 = 0x22;
      uVar5 = 0;
    }
    else {
      bVar9 = uVar5 != 0;
      uVar5 = -uVar5;
      uVar7 = -(uint)bVar9 - uVar7;
    }
  }
  else if (((int)uVar7 < 0) || (bVar9)) {
    piVar4 = _errno();
    *piVar4 = 0x22;
    return 0x7fffffffffffffff;
  }
  goto LAB_0041075f;
}

