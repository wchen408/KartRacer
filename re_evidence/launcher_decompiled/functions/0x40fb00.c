// rea decompile_all
// name: FUN_0040fb00
// address: 0x40fb00
// body: available
// range: 0x40fb00-0x40fb59 inclusive
// range: 0x40fb60-0x40fd20 inclusive
// range: 0x40fd28-0x40fdb2 inclusive
// range: 0x40fdb8-0x40fdd0 inclusive
// range: 0x40fdd8-0x40fdf0 inclusive
// range: 0x40fdf8-0x40fe05 inclusive
// range: 0x40fe10-0x40fe37 inclusive
// range: 0x40fe40-0x40fe56 inclusive
// range: 0x40fe60-0x40fe89 inclusive
// range: 0x40fea0-0x40fecb inclusive
// range: 0x40fed0-0x40fef7 inclusive
// range: 0x40ff00-0x40ff27 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


undefined4 __cdecl FUN_0040fb00(undefined4 *param_1,uint *param_2,uint *param_3)

{
  byte *pbVar1;
  char cVar2;
  uint uVar3;
  uint uVar4;
  uint *puVar5;
  char *pcVar6;
  byte bVar7;
  uint *puVar8;
  uint *puVar9;
  char *pcVar10;
  uint *puVar11;
  int iVar12;
  uint *puVar13;
  int local_30;
  uint *local_2c;
  int local_28;
  uint *local_1c;
  
  uVar3 = *param_2 & 0x1f;
  puVar5 = param_3 + ((int)*param_2 >> 5);
  if (uVar3 == 0) {
    puVar11 = puVar5 + -1;
    local_1c = puVar5;
  }
  else {
    local_1c = puVar5 + 1;
    puVar11 = puVar5;
  }
  local_1c[-1] = 0;
  pcVar6 = (char *)*param_1;
  bVar7 = pcVar6[1];
  if (bVar7 == 0) {
    return 4;
  }
  do {
    if (0x20 < bVar7) {
      if (((bVar7 == 0x30) && ((pcVar6[2] & 0xdfU) == 0x58)) &&
         (uVar4 = (uint)(byte)pcVar6[3], 0x20 < (byte)pcVar6[3])) {
        pcVar10 = pcVar6 + 3;
        pcVar6 = pcVar6 + 2;
        goto LAB_0040fb9f;
      }
      break;
    }
    bVar7 = pcVar6[2];
    pcVar6 = pcVar6 + 1;
  } while (bVar7 != 0);
  uVar4 = (uint)(byte)pcVar6[1];
  pcVar10 = pcVar6 + 1;
  if (uVar4 == 0) {
    return 4;
  }
LAB_0040fb9f:
  local_28 = 0;
  local_30 = 0;
  iVar12 = 0;
  puVar5 = puVar11;
  puVar13 = puVar11;
  do {
    bVar7 = (&DAT_004170c0)[uVar4];
    if (bVar7 == 0) {
      if (0x20 < uVar4) {
        local_2c = puVar5;
LAB_0040fede:
        if ((uVar4 != 0x29) || (local_30 == 0)) goto LAB_0040ff0b;
        *param_1 = pcVar6 + 2;
        goto LAB_0040fc7b;
      }
      if (local_30 <= local_28) {
LAB_0040fd3d:
        bVar7 = pcVar10[1];
        while (bVar7 < 0x21) {
          if (bVar7 == 0) {
            return 4;
          }
          pbVar1 = (byte *)(pcVar10 + 2);
          pcVar10 = pcVar10 + 1;
          bVar7 = *pbVar1;
        }
        if (((bVar7 != 0x30) || ((pcVar10[2] & 0xdfU) != 0x58)) ||
           (uVar4 = (uint)(byte)pcVar10[3], (byte)pcVar10[3] < 0x21)) goto LAB_0040fda8;
        bVar7 = (&DAT_004170c0)[uVar4];
        if (bVar7 != 0) {
          pcVar10 = pcVar10 + 3;
          goto LAB_0040fd90;
        }
        pcVar6 = pcVar10 + 2;
        pcVar10 = pcVar10 + 3;
        local_2c = puVar5;
        goto LAB_0040fede;
      }
      if ((puVar13 < puVar5) && (iVar12 < 8)) {
        cVar2 = '\b' - (char)iVar12;
        local_2c._0_1_ = cVar2 * '\x04';
        uVar4 = *puVar13;
        puVar8 = puVar13;
        do {
          puVar9 = puVar8 + 1;
          *puVar8 = uVar4 | puVar8[1] << (cVar2 * -4 + 0x20U & 0x1f);
          uVar4 = puVar8[1] >> ((byte)local_2c & 0x1f);
          *puVar9 = uVar4;
          puVar8 = puVar9;
        } while (puVar9 < puVar5);
      }
      if (param_3 < puVar13) {
        puVar5 = puVar13 + -1;
        puVar13[-1] = 0;
        iVar12 = 0;
        local_28 = local_30;
        puVar13 = puVar5;
        goto LAB_0040fd3d;
      }
      bVar7 = pcVar10[1];
      iVar12 = 8;
      pcVar6 = pcVar10;
    }
    else {
LAB_0040fd90:
      iVar12 = iVar12 + 1;
      local_30 = local_30 + 1;
      if (iVar12 < 9) {
        uVar4 = *puVar13 << 4;
LAB_0040fda1:
        *puVar13 = bVar7 & 0xf | uVar4;
      }
      else if (param_3 < puVar13) {
        puVar13[-1] = 0;
        uVar4 = 0;
        puVar13 = puVar13 + -1;
        iVar12 = 1;
        goto LAB_0040fda1;
      }
LAB_0040fda8:
      bVar7 = pcVar10[1];
      pcVar6 = pcVar10;
    }
    uVar4 = (uint)bVar7;
    pcVar10 = pcVar6 + 1;
  } while (uVar4 != 0);
  local_2c = puVar5;
LAB_0040fc70:
  if (local_30 == 0) {
    return 4;
  }
LAB_0040fc7b:
  if ((puVar13 < local_2c) && (iVar12 < 8)) {
    cVar2 = '\b' - (char)iVar12;
    local_30._0_1_ = cVar2 * -4 + 0x20;
    uVar4 = *puVar13;
    puVar5 = puVar13;
    do {
      puVar8 = puVar5 + 1;
      *puVar5 = uVar4 | puVar5[1] << ((byte)local_30 & 0x1f);
      uVar4 = puVar5[1] >> (cVar2 * '\x04' & 0x1fU);
      *puVar8 = uVar4;
      puVar5 = puVar8;
    } while (puVar8 < local_2c);
  }
  if (param_3 < puVar13) {
    puVar5 = puVar13;
    puVar8 = param_3;
    do {
      puVar9 = puVar5 + 1;
      *puVar8 = *puVar5;
      puVar5 = puVar9;
      puVar8 = puVar8 + 1;
    } while (puVar9 <= puVar11);
    uVar3 = (int)puVar11 - (int)puVar13 & 0xfffffffc;
    if ((int)puVar11 + 1U < (int)puVar13 + 1U) {
      uVar3 = 0;
    }
    puVar5 = (uint *)((int)param_3 + uVar3 + 4);
    do {
      puVar13 = puVar5 + 1;
      *puVar5 = 0;
      puVar5 = puVar13;
    } while (puVar13 <= puVar11);
    uVar4 = local_1c[-1];
  }
  else {
    uVar4 = local_1c[-1];
    if (uVar3 != 0) {
      uVar4 = uVar4 & 0xffffffffU >> (-(char)uVar3 & 0x1fU);
      local_1c[-1] = uVar4;
    }
  }
  while( true ) {
    if (uVar4 != 0) {
      return 5;
    }
    if (param_3 == puVar11) break;
    uVar4 = puVar11[-1];
    puVar11 = puVar11 + -1;
  }
  *param_3 = 1;
  return 5;
LAB_0040ff0b:
  while (pcVar10 = pcVar10 + 1, uVar4 != 0x29) {
    uVar4 = (uint)*pcVar10;
    if (uVar4 == 0) {
      return 4;
    }
  }
  *param_1 = pcVar10;
  goto LAB_0040fc70;
}

