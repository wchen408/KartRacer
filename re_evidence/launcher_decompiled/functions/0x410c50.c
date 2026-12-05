// rea decompile_all
// name: FUN_00410c50
// address: 0x410c50
// body: available
// range: 0x410c50-0x410d2e inclusive
// range: 0x410d30-0x410d72 inclusive
// range: 0x410d78-0x410d8b inclusive
// range: 0x410d90-0x410dc6 inclusive
// range: 0x410dd0-0x410df0 inclusive
// range: 0x410df8-0x410e17 inclusive
// range: 0x410e20-0x410e48 inclusive
// range: 0x410e50-0x410e6b inclusive
// range: 0x410e70-0x410ed0 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


uint __cdecl
FUN_00410c50(WCHAR *param_1,byte *param_2,int param_3,uint *param_4,UINT param_5,uint param_6)

{
  uint uVar1;
  uint uVar2;
  byte bVar3;
  int *piVar4;
  byte bVar5;
  int iVar6;
  bool bVar7;
  WCHAR local_6;
  undefined4 local_4;
  
  uVar2 = local_4;
  uVar1 = *param_4;
  bVar3 = (byte)uVar1;
  local_4._2_2_ = (undefined2)(uVar1 >> 0x10);
  local_4 = uVar1;
  if (param_2 == (byte *)0x0) {
    if (0xff < uVar1) {
LAB_00410d78:
      local_4 = uVar2;
      piVar4 = _errno();
      *piVar4 = 0x16;
      return 0xffffffff;
    }
    if (param_6 == 1) {
      uVar2 = uVar1;
      if (bVar3 == 0) {
        if (param_5 == 0) {
          return 0;
        }
        goto LAB_00410e08;
      }
      goto LAB_00410d78;
    }
    if (param_5 == 0) {
      return 0;
    }
    if (bVar3 == 0) {
      if ((param_6 == 2) && (iVar6 = FUN_00410f50(0,param_5), iVar6 != 0)) {
        local_4 = local_4 & 0xffffff00;
LAB_00410db4:
        *param_4 = local_4;
        return 0xfffffffe;
      }
      goto LAB_00410e08;
    }
    local_4._0_2_ = (ushort)bVar3;
    if (bVar3 == 0) goto LAB_00410e08;
    goto LAB_00410d66;
  }
  if (0xff < uVar1) goto LAB_00410d78;
  if (param_3 == 0) {
    return 0xfffffffe;
  }
  if (param_6 == 1) {
    uVar2 = uVar1;
    if (bVar3 != 0) goto LAB_00410d78;
    if (param_5 == 0) goto LAB_00410dd0;
    bVar5 = *param_2;
LAB_00410cad:
    local_4 = CONCAT31(local_4._1_3_,bVar5);
    iVar6 = 1;
    param_6 = 1;
    if (bVar5 == 0) {
LAB_00410eb0:
      if (param_1 != (WCHAR *)0x0) {
        *param_1 = L'\0';
      }
LAB_00410e08:
      *param_4 = 0;
      return 0;
    }
  }
  else {
    if (param_5 == 0) {
LAB_00410dd0:
      bVar3 = *param_2;
      if (param_1 != (WCHAR *)0x0) {
        *param_1 = (ushort)bVar3;
      }
      return (uint)(bVar3 != 0);
    }
    bVar5 = *param_2;
    if (bVar3 == 0) {
      if (param_6 == 2) {
        iVar6 = FUN_00410f50(bVar5,param_5);
        uVar1 = local_4;
        bVar5 = *param_2;
        if (iVar6 != 0) {
          local_4 = CONCAT31(local_4._1_3_,bVar5);
          if (param_3 == 1) goto LAB_00410db4;
          local_4._2_2_ = SUB42(uVar1,2);
          local_4._0_2_ = CONCAT11(param_2[1],bVar5);
          bVar7 = bVar5 != 0;
          bVar5 = param_2[1];
          if (bVar7) goto LAB_00410e37;
          goto LAB_00410eb0;
        }
      }
      goto LAB_00410cad;
    }
    local_4._0_2_ = CONCAT11(bVar5,bVar3);
    if (bVar3 == 0) goto LAB_00410eb0;
    param_6 = 1;
LAB_00410e37:
    if (bVar5 == 0) goto LAB_00410d66;
    iVar6 = 2;
  }
  local_6 = L'\xffff';
  iVar6 = MultiByteToWideChar(param_5,8,(LPCSTR)&local_4,iVar6,&local_6,1);
  if (iVar6 == 1) {
    if (param_1 != (WCHAR *)0x0) {
      *param_1 = local_6;
    }
    *param_4 = 0;
    return param_6;
  }
LAB_00410d66:
  piVar4 = _errno();
  *piVar4 = 0x2a;
  return 0xffffffff;
}

