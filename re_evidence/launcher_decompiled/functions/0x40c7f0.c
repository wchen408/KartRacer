// rea decompile_all
// name: FUN_0040c7f0
// address: 0x40c7f0
// body: available
// range: 0x40c7f0-0x40c8e4 inclusive
// range: 0x40c8e8-0x40c90c inclusive
// range: 0x40c910-0x40c9ad inclusive
// range: 0x40c9b0-0x40c9ea inclusive
// range: 0x40c9f0-0x40ca02 inclusive
// range: 0x40ca08-0x40ca2b inclusive
// range: 0x40ca30-0x40ca67 inclusive
// range: 0x40ca70-0x40ca8a inclusive
// range: 0x40ca90-0x40cabc inclusive
// range: 0x40cac0-0x40cb14 inclusive
// range: 0x40cb18-0x40cb3c inclusive
// range: 0x40cb40-0x40cb50 inclusive
// range: 0x40cb58-0x40cb6f inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


undefined4 __fastcall
FUN_0040c7f0(undefined4 *param_1,uint *param_2,ulonglong param_3,int param_4,int param_5,
            uint *param_6)

{
  uint uVar1;
  uint uVar2;
  uint *in_EAX;
  undefined4 *puVar3;
  uint uVar4;
  int *piVar5;
  uint uVar6;
  undefined4 uVar7;
  bool bVar8;
  uint local_28;
  uint local_24;
  uint local_18;
  uint local_14;
  
  puVar3 = (undefined4 *)FUN_0040c3e0(param_3,(int *)&local_14,(int *)&local_18);
  uVar1 = *in_EAX;
  uVar4 = local_18 - uVar1;
  local_14 = local_14 + uVar4;
  if ((int)uVar4 < 1) {
    if (param_4 == 0) {
LAB_0040c8f9:
      uVar7 = 0;
      local_18 = uVar4;
      goto LAB_0040c8fb;
    }
    if (uVar4 != 0) {
      uVar6 = uVar1 - local_18;
      local_18 = uVar4;
      puVar3 = (undefined4 *)FUN_0040be30(puVar3,uVar6);
      uVar4 = local_18;
    }
    local_18 = uVar4;
    local_24 = 0;
    local_28 = 0;
  }
  else {
    if (uVar1 == 0x35) {
      if ((param_4 == 0) || (in_EAX[3] != 1)) goto LAB_0040c8f9;
LAB_0040ca30:
      local_18 = uVar4;
      local_24 = FUN_00410200((int)puVar3,uVar4);
      FUN_0040b4c0((int)puVar3,local_18);
    }
    else {
      if (param_5 == 1) goto LAB_0040ca30;
      if (param_5 == 2) {
        local_18 = uVar4;
        local_24 = FUN_00410200((int)puVar3,uVar4);
        FUN_0040b4c0((int)puVar3,local_18);
LAB_0040c880:
        puVar3 = FUN_0040c740(puVar3);
        uVar4 = 0;
        if ((uVar1 & 0x1f) != 0) {
          uVar4 = 0x20 - (uVar1 & 0x1f);
        }
        uVar6 = 0x1f;
        if (puVar3[puVar3[4] + 4] != 0) {
          for (; (uint)puVar3[puVar3[4] + 4] >> uVar6 == 0; uVar6 = uVar6 - 1) {
          }
        }
        if ((uVar6 ^ 0x1f) == uVar4) {
          local_28 = 0x20;
        }
        else {
          if (local_24 == 0) {
            local_24 = puVar3[5] & 1;
          }
          FUN_0040b4c0((int)puVar3,1);
          local_28 = 0x20;
          local_14 = local_14 + 1;
        }
        goto LAB_0040c92e;
      }
      uVar6 = uVar4 - 1;
      if (uVar6 == 0) {
        if (param_4 == 0) goto LAB_0040c8f9;
        bVar8 = (bool)(*(byte *)(puVar3 + 5) >> 1 & 1);
      }
      else {
        bVar8 = ((uint)puVar3[((int)uVar6 >> 5) + 5] >> (uVar6 & 0x1f) & 1) != 0;
      }
      local_18 = uVar4;
      local_24 = FUN_00410200((int)puVar3,uVar4);
      FUN_0040b4c0((int)puVar3,local_18);
      if (bVar8 != false) goto LAB_0040c880;
    }
    local_28 = (uint)(local_24 != 0) << 4;
  }
LAB_0040c92e:
  uVar4 = in_EAX[1];
  if ((int)local_14 < (int)uVar4) {
    uVar6 = uVar4 - local_14;
    local_14 = uVar4;
    if (((int)uVar1 < (int)uVar6) || (in_EAX[4] != 0)) {
      puVar3[4] = 0;
      *param_6 = 0x50;
      uVar4 = 0;
    }
    else {
      uVar4 = uVar6 - 1;
      if ((uVar6 != 1) && (local_24 == 0)) {
        local_24 = FUN_00410200((int)puVar3,uVar4);
      }
      uVar7 = 0;
      if (local_24 == 0 && param_4 == 0) goto LAB_0040c8fb;
      uVar2 = puVar3[((int)uVar4 >> 5) + 5];
      FUN_0040b4c0((int)puVar3,uVar6);
      *param_6 = 2;
      if ((1 << ((byte)uVar4 & 0x1f) & uVar2) == 0) {
        uVar4 = 0x50;
        if (local_24 == 0) {
          uVar4 = local_28;
        }
      }
      else {
        puVar3 = FUN_0040c740(puVar3);
        uVar4 = 0x60;
      }
    }
  }
  else if ((int)in_EAX[2] < (int)local_14) {
    local_14 = in_EAX[2] + 1;
    *param_6 = 0xa3;
    piVar5 = _errno();
    *piVar5 = 0x22;
    puVar3[4] = 0;
    uVar4 = 0;
  }
  else {
    uVar4 = local_28;
  }
  *param_2 = local_14;
  FUN_00410140(param_1,uVar1,(int)puVar3);
  *param_6 = *param_6 | uVar4;
  uVar7 = 1;
LAB_0040c8fb:
  FUN_0040b890(puVar3);
  return uVar7;
}

