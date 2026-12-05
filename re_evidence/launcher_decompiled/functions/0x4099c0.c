// rea decompile_all
// name: FUN_004099c0
// address: 0x4099c0
// body: available
// range: 0x4099c0-0x409abe inclusive
// range: 0x409ac0-0x409c4a inclusive
// range: 0x409c50-0x409c89 inclusive
// range: 0x409c90-0x409cd3 inclusive
// range: 0x409cd8-0x409d08 inclusive
// range: 0x409d10-0x409d23 inclusive
// range: 0x409d28-0x409d33 inclusive
// range: 0x409d38-0x409d5b inclusive
// range: 0x409d60-0x409f90 inclusive
// range: 0x409f98-0x40a00a inclusive
// range: 0x40a020-0x40a051 inclusive
// range: 0x40a058-0x40a159 inclusive
// range: 0x40a160-0x40a23a inclusive
// range: 0x40a240-0x40a259 inclusive
// range: 0x40a260-0x40a271 inclusive
// range: 0x40a278-0x40a4fb inclusive
// range: 0x40a500-0x40a607 inclusive
// range: 0x40a610-0x40a6ac inclusive
// range: 0x40a6b0-0x40a6c2 inclusive
// range: 0x40a6c8-0x40a72e inclusive
// range: 0x40a730-0x40a916 inclusive
// range: 0x40a920-0x40a96a inclusive
// range: 0x40a970-0x40a9fe inclusive
// range: 0x40aa00-0x40aa8e inclusive
// range: 0x40aa90-0x40ab57 inclusive
// range: 0x40ab60-0x40ac3b inclusive
// range: 0x40ac40-0x40ac8e inclusive
// range: 0x40ac90-0x40ad3c inclusive
// range: 0x40ad40-0x40adc1 inclusive
// range: 0x40adc8-0x40ae00 inclusive
// range: 0x40ae08-0x40aee1 inclusive
// range: 0x40aee8-0x40b028 inclusive
// range: 0x40b030-0x40b2a4 inclusive
// range: 0x40b2a8-0x40b4a1 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Ghidra Listing reports a terminal call at 0x409c85 to 0x409700 FUN_00409700 (external=false, thunk=false, hasNoReturn=false); fallthrough is excluded by Ghidra's flow model. The reason for the terminal flow is not established by this observation.; Ghidra Listing reports a terminal call at 0x409d04 to 0x409700 FUN_00409700 (external=false, thunk=false, hasNoReturn=false); fallthrough is excluded by Ghidra's flow model. The reason for the terminal flow is not established by this observation.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


int * __cdecl
FUN_004099c0(int *param_1,int param_2,uint *param_3,uint *param_4,uint param_5,uint param_6,
            uint *param_7,int *param_8)

{
  double dVar1;
  bool bVar2;
  double dVar3;
  ulonglong uVar4;
  bool bVar5;
  bool bVar6;
  undefined4 uVar7;
  char cVar8;
  uint uVar9;
  int iVar10;
  undefined4 *puVar11;
  uint *puVar12;
  int *piVar13;
  uint uVar14;
  uint uVar15;
  undefined4 *puVar16;
  uint uVar17;
  int iVar18;
  int iVar19;
  int iVar20;
  int iVar21;
  uint *puVar22;
  int *piVar23;
  int *piVar24;
  int *piVar25;
  float10 fVar26;
  uint local_8c;
  undefined8 local_88;
  uint local_80;
  uint local_7c;
  uint local_74;
  uint local_70;
  uint local_6c;
  int local_60;
  uint local_5c;
  undefined8 local_58;
  uint local_50;
  uint local_4c;
  undefined4 *local_48;
  uint local_44;
  char local_40;
  int *local_38;
  undefined4 *local_34;
  uint uStack_2c;
  int *local_24;
  uint local_14;
  
  uVar14 = *param_4;
  local_24 = (int *)param_5;
  local_38 = (int *)param_6;
  *param_4 = uVar14 & 0xffffffcf;
  uVar9 = uVar14 & 7;
  if (uVar9 == 3) {
    *param_7 = 0xffff8000;
    piVar13 = FUN_00409700("Infinity",param_8,8);
    return piVar13;
  }
  if ((uVar14 & 4) != 0) {
    if (uVar9 == 4) {
      *param_7 = 0xffff8000;
      piVar13 = FUN_00409700("NaN",param_8,3);
      return piVar13;
    }
    return (int *)0x0;
  }
  if (uVar9 != 0) {
    iVar18 = *param_1;
    iVar21 = 0;
    iVar10 = 0x20;
    if (0x20 < iVar18) {
      do {
        iVar10 = iVar10 * 2;
        iVar21 = iVar21 + 1;
      } while (iVar10 < iVar18);
    }
    puVar11 = (undefined4 *)FUN_0040b7a0(iVar21);
    iVar10 = iVar18 + -1 >> 5;
    iVar21 = iVar10 * 4;
    puVar12 = param_3;
    puVar22 = puVar11 + 5;
    do {
      uVar9 = *puVar12;
      puVar12 = puVar12 + 1;
      *puVar22 = uVar9;
      puVar22 = puVar22 + 1;
    } while (puVar12 <= param_3 + iVar10);
    if ((int)(param_3 + iVar10) + 1U < (int)param_3 + 1U) {
      iVar21 = 0;
    }
    iVar10 = iVar21 + 4 >> 2;
LAB_00409ac8:
    iVar21 = iVar10 + -1;
    if (puVar11[iVar10 + 4] == 0) goto LAB_00409ac0;
    uVar9 = 0x1f;
    if (puVar11[iVar10 + 4] != 0) {
      for (; (uint)puVar11[iVar10 + 4] >> uVar9 == 0; uVar9 = uVar9 - 1) {
      }
    }
    puVar11[4] = iVar10;
    iVar10 = iVar10 * 0x20 - (uVar9 ^ 0x1f);
    goto LAB_00409ae7;
  }
LAB_00409c98:
  *param_7 = 1;
  piVar13 = FUN_00409700("0",param_8,1);
  return piVar13;
LAB_00409ac0:
  iVar10 = iVar21;
  if (iVar21 == 0) goto LAB_00409d28;
  goto LAB_00409ac8;
code_r0x0040a78c:
  puVar11 = FUN_0040b900(puVar11,10,0);
  if ((undefined4 *)local_58 == local_34) {
    local_58._0_4_ = FUN_0040b900((undefined4 *)local_58,10,0);
    local_34 = (undefined4 *)local_58;
  }
  else {
    local_58._0_4_ = FUN_0040b900((undefined4 *)local_58,10,0);
    local_34 = FUN_0040b900(local_34,10,0);
  }
  local_14 = local_14 + 1;
  local_38 = piVar24;
  goto LAB_0040a7f8;
LAB_0040a035:
  local_44 = 0x20;
  *(char *)piVar24 = cVar8 + '\x01';
  local_5c = local_8c + 1;
  piVar24 = piVar23;
  piVar13 = piVar25;
LAB_0040a1f0:
  piVar25 = piVar13;
  if (piVar24 <= piVar13) {
    goto LAB_0040a200;
  }
  goto LAB_0040a50b;
LAB_00409d28:
  puVar11[4] = 0;
  iVar10 = 0;
LAB_00409ae7:
  local_14 = FUN_0040b630((int)puVar11);
  local_60 = param_2;
  if (local_14 != 0) {
    FUN_0040b4c0((int)puVar11,local_14);
    local_60 = param_2 + local_14;
    iVar10 = iVar10 - local_14;
  }
  if (puVar11[4] == 0) {
    FUN_0040b890(puVar11);
    goto LAB_00409c98;
  }
  fVar26 = FUN_0040c280((int)puVar11,(int *)&local_14);
  uStack_2c = (uint)((ulonglong)(double)fVar26 >> 0x20);
  iVar19 = local_60 + iVar10;
  iVar20 = iVar19 + -1;
  uVar4 = (ulonglong)(double)fVar26 & 0xfffffffffffff;
  local_58 = (double)(uVar4 | 0x3ff0000000000000);
  iVar21 = 1 - iVar19;
  if (-1 < iVar20) {
    iVar21 = iVar20;
  }
  dVar1 = (double)iVar20 * 0.301029995663981 +
          (local_58 - 1.5) * 0.289529654602168 + 0.1760912590558;
  if (0 < iVar21 + -0x435) {
    dVar1 = (double)(iVar21 + -0x435) * 7e-17 + dVar1;
  }
  local_50 = (uint)ROUND(dVar1);
  if ((dVar1 < 0.0) && ((double)(int)local_50 != dVar1)) {
    local_50 = local_50 - 1;
  }
  iVar21 = iVar20 * 0x100000 + (uStack_2c & 0xfffff | 0x3ff00000);
  local_58._0_4_ = (undefined4 *)uVar4;
  uVar7 = (undefined4 *)local_58;
  local_58 = (double)CONCAT44(iVar21,(undefined4 *)local_58);
  dVar1 = local_58;
  iVar20 = iVar10 - iVar20;
  uVar9 = iVar20 - 1;
  if (local_50 < 0x17) {
    if (local_58 < *(double *)(&DAT_0041a0e0 + local_50 * 8)) {
      local_50 = local_50 - 1;
      bVar5 = false;
      goto LAB_00409d68;
    }
    if (iVar20 < 1) {
      bVar5 = false;
      local_5c = 1 - iVar20;
      local_6c = 0;
      local_70 = local_50;
      uVar9 = local_50;
    }
    else {
      bVar5 = false;
      local_70 = local_50;
      local_6c = 0;
      local_5c = 0;
      uVar9 = uVar9 + local_50;
    }
  }
  else {
    bVar5 = true;
LAB_00409d68:
    local_5c = 0;
    if ((int)uVar9 < 0) {
      uVar9 = 0;
      local_5c = 1 - iVar20;
    }
    if ((int)local_50 < 0) {
      local_5c = local_5c - local_50;
      local_70 = 0;
      local_6c = -local_50;
    }
    else {
      local_70 = local_50;
      uVar9 = uVar9 + local_50;
      local_6c = 0;
    }
  }
  local_44 = 0;
  puVar16 = puVar11;
  if (param_5 < 10) {
    if ((int)param_5 < 6) {
      bVar2 = iVar19 + 0x3fdU < 0x7f8;
      if (param_5 == 4) goto LAB_0040a667;
      if (param_5 == 5) goto LAB_0040abf7;
      bVar6 = false;
      if (param_5 == 2) goto LAB_0040a66f;
      if (param_5 == 3) goto LAB_00409e10;
      goto LAB_0040a063;
    }
    local_24 = (int *)(param_5 - 4);
    bVar2 = false;
    if (local_24 == (int *)0x4) {
LAB_0040a667:
      bVar6 = true;
LAB_0040a66f:
      local_74 = 1;
      if (0 < (int)param_6) {
        local_74 = param_6;
      }
      local_14 = local_74;
      piVar13 = FUN_004096c0(local_74);
      local_4c = local_74;
      local_38 = (int *)local_74;
    }
    else {
      if (local_24 == (int *)0x5) {
LAB_0040abf7:
        bVar6 = true;
      }
      else {
        bVar6 = false;
        if (local_24 == (int *)0x2) goto LAB_0040a66f;
        local_24 = (int *)0x3;
      }
LAB_00409e10:
      local_74 = param_6 + local_50;
      local_4c = local_74 + 1;
      if ((int)local_4c < 1) {
        local_14 = 1;
        piVar13 = FUN_004096c0(1);
      }
      else {
        local_14 = local_4c;
        piVar13 = FUN_004096c0(local_4c);
      }
    }
    iVar19 = param_1[3] + -1;
    iVar20 = 0;
    piVar25 = piVar13;
    if (iVar19 == 0) {
LAB_00409e7a:
      if (((0xe < local_4c) || (!bVar2)) || (iVar20 != 0 || local_50 != 0)) goto LAB_0040a580;
      local_14 = 0;
      if ((bVar5) && (local_58 < 1.0)) {
        if (local_4c == 0) {
          dVar3 = local_58 + local_58 + 7.0;
          local_58._4_4_ = (int)((ulonglong)dVar3 >> 0x20);
          local_88 = (double)CONCAT44(local_58._4_4_ + -0x3400000,SUB84(dVar3,0));
          goto LAB_0040a53e;
        }
        if (0 < (int)local_74) {
          local_58 = local_58 * 10.0;
          local_80 = local_74;
          local_8c = 0xffffffff;
          dVar1 = local_58 * 3.0 + 7.0;
          local_88._4_4_ = (int)((ulonglong)dVar1 >> 0x20);
          local_88 = (double)CONCAT44(local_88._4_4_ + -0x3400000,SUB84(dVar1,0));
          goto LAB_00409f16;
        }
LAB_0040a568:
        iVar20 = 0;
        goto LAB_0040a580;
      }
      dVar3 = local_58 + local_58 + 7.0;
      local_88._4_4_ = (int)((ulonglong)dVar3 >> 0x20);
      local_88 = (double)CONCAT44(local_88._4_4_ + -0x3400000,SUB84(dVar3,0));
      if (local_4c == 0) {
LAB_0040a53e:
        if (local_88 < dVar1 - 5.0) {
          *(char *)piVar13 = '1';
          piVar24 = (int *)((int)piVar13 + 1);
          FUN_0040b890((undefined4 *)0x0);
          local_5c = 2;
          local_44 = 0x20;
          goto LAB_0040a50b;
        }
        if (-local_88 <= dVar1 - 5.0) goto LAB_0040a568;
        goto LAB_0040ac06;
      }
      local_8c = 0;
      local_80 = local_4c;
LAB_00409f16:
      dVar1 = local_58;
      if (bVar6) {
        piVar24 = (int *)((int)piVar13 + 1);
        local_88 = 0.5 / *(double *)(&DAT_0041a0d8 + local_80 * 8) - local_88;
        dVar3 = ROUND(local_58);
        local_58._0_1_ = (char)(int)dVar3;
        cVar8 = (char)local_58 + '0';
        local_58 = dVar1 - (double)(int)dVar3;
        *(char *)piVar13 = cVar8;
        if (local_88 <= local_58) {
          do {
            if (1.0 - local_58 < local_88) {
              uVar14 = (uint)*(byte *)((int)piVar24 + -1);
              piVar23 = piVar24;
              goto LAB_0040a02e;
            }
            local_14 = local_14 + 1;
            if ((int)local_80 <= (int)local_14) {
              if ((local_60 < 0) || (param_1[5] < 0)) {
                iVar20 = 0;
                goto LAB_0040ab00;
              }
              iVar20 = 0;
              goto LAB_0040a599;
            }
            piVar23 = (int *)((int)piVar24 + 1);
            local_88 = local_88 * 10.0;
            dVar1 = local_58 * 10.0;
            iVar20 = (int)ROUND(dVar1);
            local_58._0_1_ = (char)iVar20;
            cVar8 = (char)local_58 + '0';
            local_58 = dVar1 - (double)iVar20;
            *(char *)piVar24 = cVar8;
            piVar24 = piVar23;
          } while (local_88 <= local_58);
          goto LAB_0040b18a;
        }
        local_44 = (uint)NAN(local_58);
        if (local_58 != 0.0) {
          local_44 = 1;
        }
        local_44 = local_44 << 4;
        local_5c = local_8c + 1;
        goto LAB_0040a50b;
      }
      local_88 = *(double *)(&DAT_0041a0d8 + local_80 * 8) * local_88;
      local_14 = 1;
      piVar24 = piVar13;
      while( true ) {
        iVar18 = (int)ROUND(local_58);
        if (iVar18 != 0) {
          local_58 = local_58 - (double)iVar18;
        }
        piVar23 = (int *)((int)piVar24 + 1);
        uVar14 = iVar18 + 0x30;
        *(char *)piVar24 = (char)uVar14;
        if (local_14 == local_80) break;
        local_14 = local_14 + 1;
        local_58 = local_58 * 10.0;
        piVar24 = piVar23;
      }
      if (local_88 + 0.5 < local_58) {
LAB_0040a02e:
        do {
          piVar24 = (int *)((int)piVar23 + -1);
          cVar8 = (char)uVar14;
          if (cVar8 != '9') goto LAB_0040a035;
          if (piVar24 == piVar13) {
            local_8c = local_8c + 1;
            *(char *)piVar25 = '0';
            cVar8 = '0';
            goto LAB_0040a035;
          }
          uVar14 = (uint)*(byte *)((int)piVar23 + -2);
          piVar23 = piVar24;
        } while( true );
      }
      if (local_58 < 0.5 - local_88) {
LAB_0040b18a:
        local_44 = (uint)NAN(local_58);
        if (local_58 != 0.0) {
          local_44 = 1;
        }
        local_44 = local_44 << 4;
        local_5c = local_8c + 1;
        piVar24 = piVar23;
        goto LAB_0040a1f0;
      }
      if ((local_60 < 0) || (param_1[5] < 0)) {
        iVar20 = 0;
        goto LAB_0040a61c;
      }
      goto LAB_0040a0e0;
    }
    if (iVar19 < 0) {
      iVar19 = 2;
    }
    iVar20 = iVar19;
    if ((uVar14 & 8) != 0) {
      iVar20 = 3 - iVar19;
      goto LAB_00409e7a;
    }
LAB_0040a580:
    if ((-1 < local_60) && ((int)local_50 <= param_1[5])) {
LAB_0040a599:
      local_58 = (double)CONCAT44(iVar21,uVar7);
      dVar1 = *(double *)(&DAT_0041a0e0 + local_50 * 8);
      if ((-1 < (int)local_38) || (0 < (int)local_4c)) goto LAB_0040a0f3;
      if ((local_4c != 0) || (local_58 <= dVar1 * 5.0)) {
LAB_0040ac06:
        FUN_0040b890((undefined4 *)0x0);
        local_44 = 0x10;
        local_5c = -(int)local_38;
        piVar24 = piVar13;
        goto LAB_0040a200;
      }
      *(char *)piVar13 = '1';
      piVar24 = (int *)((int)piVar13 + 1);
      FUN_0040b890((undefined4 *)0x0);
      local_44 = 0x20;
      local_5c = local_50 + 2;
      goto LAB_0040a50b;
    }
    if (bVar6) {
LAB_0040ab00:
      iVar21 = param_1[1];
      if ((local_60 - (iVar18 - iVar10) < iVar21) && (((int)local_24 - 3U & 0xfffffffd) != 0))
      goto LAB_0040a306;
      uVar14 = local_4c - 1;
      if ((int)uVar14 <= (int)local_6c) {
        local_48 = (undefined4 *)(local_6c - uVar14);
        if ((int)local_4c < 0) {
          local_14 = 0;
          local_7c = local_5c - local_4c;
        }
        else {
          local_14 = local_4c;
          uVar9 = uVar9 + local_4c;
          local_7c = local_5c;
          local_5c = local_5c + local_4c;
        }
        goto LAB_0040a35e;
      }
      goto LAB_0040acc7;
    }
LAB_0040a61c:
    if ((local_5c == 0) || (uVar9 == 0)) {
      if (local_6c != 0) goto LAB_0040ac90;
      local_34 = (undefined4 *)0x0;
      local_7c = local_5c;
    }
    else {
      local_14 = local_5c;
      if ((int)uVar9 < (int)local_5c) {
        local_14 = uVar9;
      }
      local_7c = local_5c - local_14;
      uVar9 = uVar9 - local_14;
      local_5c = local_7c;
      if (local_6c == 0) {
        local_34 = (undefined4 *)0x0;
      }
      else {
LAB_0040ac90:
        puVar11 = FUN_0040bc80(puVar11,local_6c);
        local_6c = 0;
        local_34 = (undefined4 *)0x0;
        local_7c = local_5c;
      }
    }
LAB_0040a3b4:
    local_48 = (undefined4 *)FUN_0040b9f0(1);
    if (local_70 == 0) {
      if ((iVar10 == 1 && (int)local_24 < 2) && (param_1[1] + 1 < param_2)) {
        local_5c = local_5c + 1;
        uVar9 = uVar9 + 1;
        local_70 = 1;
      }
      uVar14 = 0x1f;
    }
    else {
      local_48 = FUN_0040bc80(local_48,local_70);
      if ((!(iVar10 == 1 && (int)local_24 < 2)) || (param_2 <= param_1[1] + 1)) {
        local_70 = 0;
      }
      else {
        local_5c = local_5c + 1;
        uVar9 = uVar9 + 1;
        local_70 = 1;
      }
      uVar14 = 0x1f;
      if (local_48[local_48[4] + 4] != 0) {
        for (; (uint)local_48[local_48[4] + 4] >> uVar14 == 0; uVar14 = uVar14 - 1) {
        }
      }
      uVar14 = uVar14 ^ 0x1f;
    }
    uVar14 = (uVar14 - uVar9) - 4 & 0x1f;
    local_14 = uVar14;
    if (0 < (int)(local_5c + uVar14)) {
      puVar11 = (undefined4 *)FUN_0040be30(puVar11,local_5c + uVar14);
    }
    if (0 < (int)(local_14 + uVar9)) {
      local_48 = (undefined4 *)FUN_0040be30(local_48,local_14 + uVar9);
    }
    bVar2 = (int)local_24 < 3;
    local_58._0_4_ = local_34;
    if ((!bVar5) || (uVar9 = FUN_0040bfc0((int)puVar11,(int)local_48), -1 < (int)uVar9)) {
      if ((0 < (int)local_4c) || (bVar2)) {
        local_5c = local_50 + 1;
        if (local_6c != 0) {
LAB_0040a6df:
          local_58._0_4_ = local_34;
          if (0 < (int)(uVar14 + local_7c)) {
            local_58._0_4_ = (undefined4 *)FUN_0040be30(local_34,uVar14 + local_7c);
          }
          local_34 = (undefined4 *)local_58;
          if (local_70 != 0) {
            puVar16 = (undefined4 *)FUN_0040b7a0(((undefined4 *)local_58)[1]);
            memcpy(puVar16 + 3,(undefined4 *)local_58 + 3,((undefined4 *)local_58)[4] * 4 + 8);
            local_34 = (undefined4 *)FUN_0040be30(puVar16,1);
          }
          local_14 = 1;
          local_38 = piVar13;
LAB_0040a7f8:
          uVar9 = FUN_004097b0((int)puVar11,(int)local_48);
          uVar14 = uVar9 + 0x30;
          uVar15 = FUN_0040bfc0((int)puVar11,(int)(undefined4 *)local_58);
          puVar16 = (undefined4 *)FUN_0040c040((int)local_48,(int)local_34);
          if (puVar16[3] == 0) {
            uVar17 = FUN_0040bfc0((int)puVar11,(int)puVar16);
            FUN_0040b890(puVar16);
            if ((!(local_24 != (int *)0x0 || uVar17 != 0)) &&
               (uVar17 = 0, !((*param_3 & 1) != 0 || iVar20 != 0))) {
              if (uVar14 == 0x39) goto LAB_0040b363;
              if ((int)uVar15 < 1) {
                local_44 = 0x10;
                if ((int)puVar11[4] < 2) {
                  local_44 = (uint)(puVar11[5] != 0) << 4;
                }
              }
              else {
                local_44 = 0x20;
                uVar14 = uVar9 + 0x31;
              }
              *(char *)local_38 = (char)uVar14;
              piVar24 = (int *)((int)local_38 + 1);
              goto LAB_0040a8d0;
            }
          }
          else {
            FUN_0040b890(puVar16);
            uVar17 = 1;
          }
          if (((int)uVar15 < 0) ||
             ((uVar15 == 0 && local_24 == (int *)0x0 && ((*param_3 & 1) == 0)))) {
            if (iVar20 == 0) {
              local_44 = 0;
              if (0 < (int)uVar17) goto LAB_0040b1ce;
LAB_0040b21e:
              if ((int)puVar11[4] < 2) {
                if (puVar11[5] != 0) {
                  local_44 = 0x10;
                }
              }
              else {
LAB_0040b228:
                local_44 = 0x10;
              }
            }
            else {
              if (((int)puVar11[4] < 2) && (puVar11[5] == 0)) {
                if ((int)uVar17 < 1) goto LAB_0040af92;
LAB_0040b1ce:
                puVar11 = (undefined4 *)FUN_0040be30(puVar11,1);
                uVar15 = FUN_0040bfc0((int)puVar11,(int)local_48);
                if ((0 < (int)uVar15) || ((uVar15 == 0 && ((uVar14 & 1) != 0)))) {
                  if (uVar14 == 0x39) goto LAB_0040b363;
                  uVar14 = uVar9 + 0x31;
                }
                local_44 = 0x20;
                goto LAB_0040b21e;
              }
              if (iVar20 == 2) goto LAB_0040b228;
              local_24 = (int *)uVar14;
              while (uVar14 = FUN_0040bfc0((int)local_48,(int)local_34), 0 < (int)uVar14) {
                *(char *)local_38 = (char)local_24;
                puVar16 = FUN_0040b900(local_34,10,0);
                if ((undefined4 *)local_58 == local_34) {
                  local_58._0_4_ = puVar16;
                }
                puVar11 = FUN_0040b900(puVar11,10,0);
                uVar14 = FUN_004097b0((int)puVar11,(int)local_48);
                local_24 = (int *)(uVar14 + 0x30);
                local_34 = puVar16;
                local_38 = (int *)((int)local_38 + 1);
              }
              if (local_24 == (int *)0x39) {
LAB_0040b363:
                local_24 = (int *)((int)local_38 + 1);
                *(char *)local_38 = '9';
                goto LAB_0040ac48;
              }
              uVar14 = (int)local_24 + 1;
              local_44 = 0x20;
            }
LAB_0040af92:
            *(char *)local_38 = (char)uVar14;
            piVar24 = (int *)((int)local_38 + 1);
            goto LAB_0040a8d0;
          }
          piVar24 = (int *)((int)local_38 + 1);
          local_40 = (char)uVar14;
          if ((0 < (int)uVar17) && (iVar20 != 2)) {
            if (uVar14 == 0x39) goto LAB_0040b363;
            local_44 = 0x20;
            *(char *)local_38 = local_40 + '\x01';
            goto LAB_0040a8d0;
          }
          *(char *)local_38 = local_40;
          if (local_14 != local_4c) goto code_r0x0040a78c;
          goto LAB_0040aa51;
        }
LAB_0040a9f0:
        local_14 = 1;
        piVar25 = piVar13;
        while( true ) {
          piVar24 = (int *)((int)piVar25 + 1);
          uVar14 = FUN_004097b0((int)puVar11,(int)local_48);
          uVar14 = uVar14 + 0x30;
          *(char *)piVar25 = (char)uVar14;
          if ((int)local_4c <= (int)local_14) break;
          puVar11 = FUN_0040b900(puVar11,10,0);
          local_14 = local_14 + 1;
          piVar25 = piVar24;
        }
        local_58._0_4_ = (undefined4 *)0x0;
LAB_0040aa51:
        if (iVar20 == 0) {
          puVar11 = (undefined4 *)FUN_0040be30(puVar11,1);
          uVar9 = FUN_0040bfc0((int)puVar11,(int)local_48);
          if (((int)uVar9 < 1) && ((uVar9 != 0 || ((uVar14 & 1) == 0)))) goto LAB_0040ada8;
LAB_0040ac34:
          local_24 = piVar24;
LAB_0040ac48:
          do {
            piVar24 = local_24;
            local_24 = (int *)((int)piVar24 + -1);
            if (*(char *)((int)piVar24 + -1) != '9') {
              local_44 = 0x20;
              *(char *)local_24 = *(char *)((int)piVar24 + -1) + '\x01';
              goto LAB_0040a8d0;
            }
          } while (local_24 != piVar13);
          local_44 = 0x20;
          *(char *)piVar13 = '1';
          local_5c = local_50 + 2;
        }
        else {
          if (iVar20 == 2) {
LAB_0040ada8:
            local_44 = 0x10;
            if (1 < (int)puVar11[4]) goto LAB_0040a8d0;
            iVar18 = puVar11[5];
          }
          else if ((1 < (int)puVar11[4]) || (iVar18 = 0, puVar11[5] != 0)) goto LAB_0040ac34;
          local_44 = (uint)(iVar18 != 0) << 4;
        }
LAB_0040a8d0:
        FUN_0040b890(local_48);
        if (local_34 != (undefined4 *)0x0) {
          if (((undefined4 *)local_58 != (undefined4 *)0x0) && ((undefined4 *)local_58 != local_34))
          {
            FUN_0040b890((undefined4 *)local_58);
          }
          FUN_0040b890(local_34);
        }
        goto LAB_0040a1f0;
      }
    }
    else {
      uVar9 = local_50 - 1;
      puVar11 = FUN_0040b900(puVar11,10,0);
      if (local_6c == 0) {
        if (bVar2 || 0 < (int)local_74) {
          local_5c = local_50;
          local_4c = local_74;
          local_50 = uVar9;
          goto LAB_0040a9f0;
        }
      }
      else {
        local_34 = FUN_0040b900(local_34,10,0);
        local_58._0_4_ = local_34;
        if (bVar2 || 0 < (int)local_74) {
          local_5c = local_50;
          local_4c = local_74;
          local_50 = uVar9;
          goto LAB_0040a6df;
        }
      }
      local_4c = local_74;
      local_50 = uVar9;
    }
    piVar25 = piVar13;
    if (local_4c == 0) {
      local_48 = FUN_0040b900(local_48,5,0);
      uVar14 = FUN_0040bfc0((int)puVar11,(int)local_48);
      if (0 < (int)uVar14) {
        *(char *)piVar13 = '1';
        piVar24 = (int *)((int)piVar13 + 1);
        FUN_0040b890(local_48);
        local_5c = local_50 + 2;
        if ((undefined4 *)local_58 != (undefined4 *)0x0) {
          FUN_0040b890((undefined4 *)local_58);
        }
        local_44 = 0x20;
        goto LAB_0040a50b;
      }
    }
    FUN_0040b890(local_48);
    local_5c = -(int)local_38;
    if ((undefined4 *)local_58 != (undefined4 *)0x0) {
      FUN_0040b890((undefined4 *)local_58);
    }
    local_44 = 0x10;
    piVar24 = piVar13;
    goto LAB_0040a200;
  }
  local_24 = (int *)0x0;
LAB_0040a063:
  local_14 = (int)ROUND((double)iVar18 * 0.30103) + 3;
  piVar13 = FUN_004096c0(local_14);
  if ((local_60 < 0) || (param_1[5] < (int)local_50)) {
    local_14 = (iVar18 - iVar10) + 1;
    iVar21 = param_1[1];
    if (local_60 - (iVar18 - iVar10) < iVar21) {
      iVar20 = 0;
      local_38 = (int *)0x0;
      local_74 = 0xffffffff;
      local_4c = 0xffffffff;
LAB_0040a306:
      local_14 = (local_60 - iVar21) + 1;
      if (((int)local_24 < 2 || (int)local_4c < 1) || ((int)local_14 <= (int)local_4c)) {
        local_48 = (undefined4 *)local_6c;
        uVar9 = uVar9 + local_14;
        local_7c = local_5c;
        local_5c = local_5c + local_14;
        goto LAB_0040a35e;
      }
      uVar14 = local_4c - 1;
      if ((int)uVar14 <= (int)local_6c) {
        local_48 = (undefined4 *)(local_6c - uVar14);
        local_14 = local_4c;
        uVar9 = uVar9 + local_4c;
        local_7c = local_5c;
        local_5c = local_4c + local_5c;
        goto LAB_0040a35e;
      }
LAB_0040acc7:
      local_70 = local_70 + (uVar14 - local_6c);
      uVar9 = uVar9 + local_4c;
      local_14 = local_4c;
      local_34 = (undefined4 *)FUN_0040b9f0(1);
      if (local_5c == 0) {
        local_7c = 0;
        local_6c = uVar14;
        local_5c = local_5c + local_4c;
      }
      else {
        local_14 = local_5c;
        if ((int)uVar9 <= (int)local_5c) {
          local_14 = uVar9;
        }
        local_7c = local_5c - local_14;
        uVar9 = uVar9 - local_14;
        local_5c = (local_5c + local_4c) - local_14;
        local_6c = uVar14;
      }
    }
    else {
      iVar20 = 0;
      local_38 = (int *)0x0;
      local_48 = (undefined4 *)local_6c;
      uVar9 = uVar9 + local_14;
      local_74 = 0xffffffff;
      local_7c = local_5c;
      local_5c = local_5c + local_14;
      local_4c = 0xffffffff;
LAB_0040a35e:
      local_34 = (undefined4 *)FUN_0040b9f0(1);
      if ((local_7c != 0) && (0 < (int)uVar9)) {
        local_14 = local_7c;
        if ((int)uVar9 < (int)local_7c) {
          local_14 = uVar9;
        }
        local_5c = local_5c - local_14;
        local_7c = local_7c - local_14;
        uVar9 = uVar9 - local_14;
      }
      if (local_6c == 0) {
LAB_0040a3ac:
        local_6c = 1;
        goto LAB_0040a3b4;
      }
      if (local_48 != (undefined4 *)0x0) {
        local_34 = FUN_0040bc80(local_34,(uint)local_48);
        puVar16 = (undefined4 *)FUN_0040baa0((int)local_34,(int)puVar11);
        FUN_0040b890(puVar11);
        local_6c = local_6c - (int)local_48;
        puVar11 = puVar16;
        if (local_6c == 0) goto LAB_0040a3ac;
      }
    }
    puVar11 = FUN_0040bc80(puVar16,local_6c);
    local_6c = 1;
    goto LAB_0040a3b4;
  }
  local_4c = 0xffffffff;
LAB_0040a0e0:
  iVar20 = 0;
  dVar1 = *(double *)(&DAT_0041a0e0 + local_50 * 8);
LAB_0040a0f3:
  local_58 = (double)CONCAT44(iVar21,uVar7);
  local_14 = 1;
  piVar24 = (int *)((int)piVar13 + 1);
  local_24 = (int *)(int)ROUND(local_58 / dVar1);
  *(char *)piVar13 = (char)local_24 + '0';
  local_5c = local_50 + 1;
  local_58 = local_58 - (double)(int)local_24 * dVar1;
  piVar23 = piVar24;
  if (local_58 != 0.0) {
    do {
      if (local_14 == local_4c) {
        if (iVar20 == 0) {
          if ((local_58 + local_58 <= dVar1) &&
             ((local_58 + local_58 != dVar1 || (((uint)local_24 & 1) == 0)))) goto LAB_0040a1d7;
        }
        else if (iVar20 != 1) {
LAB_0040a1d7:
          local_44 = 0x10;
          piVar24 = piVar23;
          break;
        }
        uVar14 = (uint)*(byte *)((int)piVar23 + -1);
        local_8c = local_50;
        piVar25 = piVar13;
        goto LAB_0040a02e;
      }
      local_14 = local_14 + 1;
      piVar24 = (int *)((int)piVar23 + 1);
      local_24 = (int *)(int)ROUND((local_58 * 10.0) / dVar1);
      *(char *)piVar23 = (char)local_24 + '0';
      local_58 = local_58 * 10.0 - (double)(int)local_24 * dVar1;
      piVar23 = piVar24;
    } while (local_58 != 0.0);
    goto LAB_0040a1f0;
  }
  piVar25 = piVar13;
LAB_0040a50b:
  do {
    if (*(char *)((int)piVar24 + -1) != '0') break;
    piVar24 = (int *)((int)piVar24 + -1);
  } while (piVar13 != piVar24);
LAB_0040a200:
  FUN_0040b890(puVar11);
  *(char *)piVar24 = '\0';
  *param_7 = local_5c;
  if (param_8 != (int *)0x0) {
    *param_8 = (int)piVar24;
  }
  *param_4 = *param_4 | local_44;
  return piVar25;
}

