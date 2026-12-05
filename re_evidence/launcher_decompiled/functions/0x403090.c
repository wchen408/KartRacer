// rea decompile_all
// name: FUN_00403090
// address: 0x403090
// body: available
// range: 0x403090-0x40325c inclusive
// range: 0x403260-0x4032c3 inclusive
// range: 0x4032c8-0x403320 inclusive
// range: 0x403328-0x403333 inclusive
// range: 0x403338-0x403434 inclusive
// range: 0x403438-0x4034f6 inclusive
// range: 0x403500-0x40358d inclusive
// range: 0x403590-0x4035bb inclusive
// range: 0x4035c0-0x4035dc inclusive
// range: 0x4035e0-0x4035f6 inclusive
// range: 0x403600-0x40360e inclusive
// range: 0x403610-0x4036c7 inclusive
// range: 0x4036d0-0x40372e inclusive
// range: 0x403730-0x40373d inclusive
// range: 0x403740-0x4037da inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


/* WARNING: Unable to track spacebase fully for stack */
/* WARNING: Type propagation algorithm not settling */

void __fastcall FUN_00403090(uint param_1,uint param_2,int *param_3)

{
  uint uVar1;
  byte bVar2;
  uint in_EAX;
  uint uVar3;
  int iVar4;
  int iVar5;
  byte bVar6;
  byte *extraout_ECX;
  byte *pbVar7;
  byte *extraout_ECX_00;
  byte *extraout_ECX_01;
  byte *extraout_ECX_02;
  byte bVar8;
  undefined1 *puVar9;
  int *piVar10;
  byte *pbVar11;
  byte *pbVar12;
  byte *pbVar13;
  uint uVar14;
  uint uVar15;
  uint uVar16;
  bool bVar17;
  undefined1 auStackY_c4 [128];
  undefined4 in_stack_ffffffbc;
  byte *local_38;
  int local_34;
  undefined4 local_30;
  uint local_2c;
  uint local_28;
  uint local_24;
  byte *local_20;
  byte *local_1c;
  byte *local_18;
  byte *local_14;
  
  local_2c = param_2;
  local_28 = param_1;
  local_24 = in_EAX;
  if (in_EAX == 0x6f) {
    local_34 = param_3[3];
    uVar16 = param_3[1];
    local_30 = uVar16;
    if (((uVar16 & 0x1000) == 0) || ((short)param_3[7] == 0)) {
      local_38 = (byte *)param_3[2];
      uVar3 = FUN_004026a0(in_stack_ffffffbc);
      piVar10 = (int *)(auStackY_c4 + -uVar3 + 0x80);
      local_18 = (byte *)0x3;
      local_20 = (byte *)((int)&local_30 + -uVar3 + 3 & 0xfffffff0);
      pbVar7 = extraout_ECX_00;
    }
    else {
      local_18 = (byte *)0x3;
LAB_004030f4:
      uVar16 = local_30;
      local_38 = (byte *)param_3[2];
      uVar3 = FUN_004026a0(in_stack_ffffffbc);
      iVar5 = -uVar3;
      puVar9 = auStackY_c4 + iVar5 + 0x80;
      piVar10 = (int *)(auStackY_c4 + iVar5 + 0x80);
      local_20 = (byte *)((int)&local_30 + iVar5 + 3 & 0xfffffff0);
      pbVar7 = extraout_ECX;
      if (local_24 != 0x6f) goto LAB_00403132;
    }
    bVar8 = 7;
    if (local_2c != 0 || local_28 != 0) goto LAB_00403152;
    param_3[1] = local_30 & 0xfffff7ff;
    iVar5 = local_34;
    pbVar12 = local_20;
    if (0 < local_34) goto LAB_00403470;
    if (local_34 != 0) {
LAB_00403730:
      *local_20 = 0x30;
      pbVar11 = local_20 + 1;
      goto LAB_004034a9;
    }
    pbVar11 = local_20;
    if ((int)local_38 < 1) goto LAB_00403679;
    iVar5 = 0;
LAB_004033d0:
    local_18 = local_38 + -iVar5;
    param_3[2] = (int)(local_38 + -iVar5);
    uVar16 = param_3[1];
    local_30 = uVar16;
    uVar3 = uVar16 & 0x800;
    if (local_24 == 0x6f) {
LAB_00403540:
      uVar3 = uVar16;
      if ((-1 < local_34) || ((local_30 & 0x600) != 0x200)) goto joined_r0x00403551;
    }
    else {
LAB_004033f3:
      if (uVar3 == 0) goto LAB_00403540;
      local_18 = local_18 + -2;
      if ((int)local_18 < 1) goto LAB_0040340a;
      if ((-1 < local_34) || ((local_30 & 0x600) != 0x200)) {
LAB_0040322c:
        *pbVar11 = (byte)local_24;
        pbVar11[1] = 0x30;
        pbVar11 = pbVar11 + 2;
        uVar3 = local_30;
        goto joined_r0x00403551;
      }
    }
    pbVar7 = local_18 + (int)pbVar11;
    if (((int)pbVar7 - (int)pbVar11 & 1U) == 0) {
LAB_00403640:
      do {
        *pbVar11 = 0x30;
        pbVar12 = pbVar11 + 2;
        pbVar11[1] = 0x30;
        pbVar11 = pbVar12;
      } while (pbVar12 != pbVar7);
    }
    else {
      *pbVar11 = 0x30;
      if (pbVar11 + 1 != pbVar7) {
        pbVar11 = pbVar11 + 1;
        goto LAB_00403640;
      }
    }
    local_18 = (byte *)0xffffffff;
    pbVar11 = pbVar7;
    if ((local_24 != 0x6f) && ((local_30 & 0x800) != 0)) {
      *pbVar7 = (byte)local_24;
      pbVar11 = pbVar7 + 2;
      pbVar7[1] = 0x30;
    }
  }
  else {
    if ((in_EAX & 0xffffffdf) == 0x42) {
      local_18 = (byte *)0x1;
    }
    else {
      local_18 = (byte *)0x4;
    }
    local_34 = param_3[3];
    uVar16 = param_3[1];
    local_30 = uVar16;
    if ((uVar16 & 0x1000) == 0) {
      local_38 = (byte *)param_3[2];
    }
    else {
      if ((short)param_3[7] != 0) goto LAB_004030f4;
      local_38 = (byte *)param_3[2];
    }
    uVar3 = FUN_004026a0(in_stack_ffffffbc);
    puVar9 = auStackY_c4 + -uVar3 + 0x80;
    local_20 = (byte *)((int)&local_30 + -uVar3 + 3 & 0xfffffff0);
    pbVar7 = extraout_ECX_02;
LAB_00403132:
    piVar10 = (int *)puVar9;
    if ((local_24 & 0xffffffdf) == 0x42) {
      bVar8 = 1;
      if (!(local_2c == 0 && local_28 == 0)) goto LAB_00403152;
LAB_00403449:
      uVar16 = local_30 & 0xfffff7ff;
      param_3[1] = uVar16;
      if (0 < local_34) {
        iVar5 = local_34;
        pbVar12 = local_20;
        goto LAB_00403470;
      }
      if (local_34 != 0) goto LAB_00403730;
      if ((int)local_38 < 1) {
        param_3[2] = -1;
        return;
      }
      pbVar11 = local_20;
LAB_004037ab:
      local_18 = local_38;
      param_3[2] = (int)local_38;
      piVar10 = (int *)puVar9;
      uVar3 = uVar16;
joined_r0x00403551:
      if ((uVar3 & 0x400) == 0) {
        pbVar12 = local_18 + -1;
        local_18 = pbVar12;
        do {
          *(undefined4 *)((int)piVar10 + -4) = 0x40356c;
          FUN_00402830(pbVar7,param_3);
          bVar17 = pbVar12 != (byte *)0x0;
          pbVar12 = pbVar12 + -1;
          pbVar7 = extraout_ECX_01;
        } while (bVar17);
        local_18 = pbVar12;
        if (pbVar11 <= local_20) {
          return;
        }
        local_1c = (byte *)0xfffffffe;
        pbVar7 = local_20;
        uVar16 = param_3[1];
      }
      else {
        pbVar12 = local_18 + -1;
        if (pbVar11 <= local_20) {
LAB_004032e2:
          do {
            if (((uVar16 & 0x4000) == 0) && (iVar5 = param_3[8], param_3[9] <= iVar5)) {
LAB_004032d2:
              param_3[8] = iVar5 + 1;
            }
            else {
              if ((uVar16 & 0x2000) == 0) {
                *(undefined1 *)(*param_3 + param_3[8]) = 0x20;
                iVar5 = param_3[8];
                goto LAB_004032d2;
              }
              piVar10[1] = *param_3;
              *piVar10 = 0x20;
              piVar10[-1] = 0x40330c;
              fputc(*piVar10,(FILE *)piVar10[1]);
              param_3[8] = param_3[8] + 1;
            }
            if (pbVar12 == (byte *)0x0) {
              return;
            }
            uVar16 = param_3[1];
            pbVar12 = pbVar12 + -1;
          } while( true );
        }
        local_1c = pbVar12;
        pbVar7 = local_20;
      }
      goto LAB_00403276;
    }
    bVar8 = 0xf;
    if (!(local_2c != 0 || local_28 != 0)) goto LAB_00403449;
LAB_00403152:
    local_14 = local_20;
    local_1c = (byte *)(CONCAT31(local_1c._1_3_,(byte)local_24) & 0xffffff20);
    uVar3 = local_2c;
    uVar15 = local_28;
    pbVar11 = local_14;
    do {
      local_14 = pbVar11;
      pbVar11 = local_14 + 1;
      bVar2 = (byte)uVar3 & bVar8;
      bVar6 = bVar2 + 0x30;
      bVar2 = bVar2 + 0x37 | (byte)local_1c;
      if (bVar6 < 0x3a) {
        bVar2 = bVar6;
      }
      *local_14 = bVar2;
      uVar1 = uVar15 << 0x20 - ((byte)local_18 & 0x1f);
      uVar14 = uVar15 >> ((byte)local_18 & 0x1f);
      uVar15 = uVar14;
      uVar3 = uVar3 >> ((byte)local_18 & 0x1f) | uVar1;
      if (((byte)local_18 & 0x20) != 0) {
        uVar15 = 0;
        uVar3 = uVar14;
      }
    } while (uVar3 != 0 || uVar15 != 0);
    pbVar7 = local_20;
    pbVar12 = pbVar11;
    if (pbVar11 == local_20) {
      uVar16 = local_30 & 0xfffff7ff;
      param_3[1] = uVar16;
      iVar5 = local_34;
      if (local_34 < 1) {
        if (local_24 == 0x6f) {
LAB_0040375e:
          if (local_34 != 0) {
LAB_004036bd:
            *pbVar11 = 0x30;
            pbVar11 = pbVar11 + 1;
          }
          goto LAB_004034a9;
        }
        if (local_34 != 0) goto LAB_00403730;
        puVar9 = (undefined1 *)piVar10;
        if (0 < (int)local_38) goto LAB_004037ab;
        param_3[2] = -1;
      }
      else {
LAB_00403470:
        pbVar11 = pbVar12 + iVar5;
        if (((int)pbVar11 - (int)pbVar12 & 1U) == 0) {
LAB_00403490:
          do {
            *pbVar12 = 0x30;
            pbVar13 = pbVar12 + 2;
            pbVar12[1] = 0x30;
            pbVar12 = pbVar13;
          } while (pbVar13 != pbVar11);
        }
        else {
          *pbVar12 = 0x30;
          if (pbVar12 + 1 != pbVar11) {
            pbVar12 = pbVar12 + 1;
            goto LAB_00403490;
          }
        }
        if (pbVar11 == local_20) goto LAB_00403730;
LAB_004034a9:
        iVar5 = (int)pbVar11 - (int)local_20;
        if (iVar5 < (int)local_38) goto LAB_004033d0;
        param_3[2] = -1;
        if (local_24 == 0x6f) goto LAB_00403680;
        uVar16 = param_3[1];
        local_30 = uVar16;
LAB_004034d6:
        if ((local_30 & 0x800) != 0) {
          pbVar11[1] = 0x30;
          local_18 = (byte *)0xffffffff;
          *pbVar11 = (byte)local_24;
          pbVar11 = pbVar11 + 2;
          goto LAB_00403417;
        }
      }
      local_18 = (byte *)0xffffffff;
      if (pbVar11 <= local_20) {
        return;
      }
      local_1c = (byte *)0xfffffffe;
      pbVar7 = local_20;
      goto LAB_00403276;
    }
    if (local_34 < 1) {
      uVar3 = local_30 & 0x800;
      if (local_24 == 0x6f) {
        if (uVar3 != 0) {
          *pbVar11 = 0x30;
          pbVar11 = local_14 + 2;
          if (pbVar11 == local_20) goto LAB_0040375e;
          goto LAB_004034a9;
        }
        if ((int)pbVar11 - (int)local_20 < (int)local_38) {
          local_18 = local_38 + -((int)pbVar11 - (int)local_20);
          param_3[2] = (int)(local_38 + -((int)pbVar11 - (int)local_20));
          uVar16 = local_30;
          goto LAB_00403540;
        }
LAB_00403679:
        param_3[2] = -1;
LAB_00403680:
        if (pbVar11 <= local_20) {
          return;
        }
        local_18 = (byte *)0xffffffff;
        uVar16 = param_3[1];
        local_1c = (byte *)0xfffffffe;
        pbVar7 = local_20;
        goto LAB_00403276;
      }
      if ((int)local_38 <= (int)pbVar11 - (int)local_20) {
LAB_00403740:
        param_3[2] = -1;
        goto LAB_004034d6;
      }
      pbVar7 = local_38 + -((int)pbVar11 - (int)local_20);
      local_18 = pbVar7;
      param_3[2] = (int)pbVar7;
      goto LAB_004033f3;
    }
    iVar4 = (int)pbVar11 - (int)local_20;
    iVar5 = local_34 - iVar4;
    if (0 < local_34 - iVar4) goto LAB_00403470;
    if (local_24 == 0x6f) {
      if ((local_30 & 0x800) != 0) {
        *pbVar11 = 0x30;
        pbVar11 = local_14 + 2;
        if (local_20 != pbVar11) goto LAB_004034a9;
        goto LAB_004036bd;
      }
      if ((int)local_38 <= iVar4) goto LAB_00403679;
      local_18 = local_38 + -iVar4;
      param_3[2] = (int)(local_38 + -iVar4);
      uVar16 = local_30;
      goto LAB_00403540;
    }
    if ((int)local_38 <= iVar4) goto LAB_00403740;
    pbVar7 = local_38 + -iVar4;
    local_18 = pbVar7;
    param_3[2] = (int)pbVar7;
    uVar3 = uVar16;
    if ((local_30 & 0x800) == 0) goto joined_r0x00403551;
    local_18 = pbVar7 + -2;
    if (0 < (int)(pbVar7 + -2)) goto LAB_0040322c;
LAB_0040340a:
    pbVar11[1] = 0x30;
    *pbVar11 = (byte)local_24;
    pbVar11 = pbVar11 + 2;
  }
LAB_00403417:
  if (pbVar11 <= local_20) {
    return;
  }
  local_1c = local_18 + -1;
  pbVar7 = local_20;
  uVar16 = local_30;
LAB_00403276:
  do {
    pbVar11 = pbVar11 + -1;
    if (((uVar16 & 0x4000) == 0) && (iVar5 = param_3[8], param_3[9] <= iVar5)) {
LAB_00403269:
      param_3[8] = iVar5 + 1;
      pbVar12 = local_1c;
    }
    else {
      bVar8 = *pbVar11;
      if ((uVar16 & 0x2000) == 0) {
        *(byte *)(*param_3 + param_3[8]) = bVar8;
        iVar5 = param_3[8];
        goto LAB_00403269;
      }
      local_14 = pbVar7;
      piVar10[1] = *param_3;
      *piVar10 = (int)(char)bVar8;
      piVar10[-1] = 0x4032a5;
      fputc(*piVar10,(FILE *)piVar10[1]);
      param_3[8] = param_3[8] + 1;
      pbVar12 = local_1c;
      pbVar7 = local_14;
    }
    local_1c = pbVar12;
    if (pbVar11 <= pbVar7) break;
    uVar16 = param_3[1];
  } while( true );
  if ((int)local_18 < 1) {
    return;
  }
  uVar16 = param_3[1];
  goto LAB_004032e2;
}

