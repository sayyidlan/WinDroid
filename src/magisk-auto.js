'use strict';
/**
 * WinDroid: Magisk one-click.
 *
 * ApkStart's magisk.js only accepts a user-supplied patched ramdisk
 * (`-ramdisk <file>`) and never patches anything itself. WinDroid
 * automates the step the user currently has to do by hand:
 *
 *   1. Take the stock ramdisk.img from the selected system image.
 *   2. Ask the Magisk app (installed as a normal APK in the emulator)
 *      to patch it, producing ramdisk-magisk.img.
 *   3. Launch the emulator with `-ramdisk ramdisk-magisk.img`.
 *   4. If patching fails, boot normally without root - never brick
 *      the boot. Root is a reversible toggle in settings.
 *
 * This file is the plan + the safe launch-args helper. The actual
 * patching step runs inside the emulator via adb + the Magisk app,
 * so no Magisk binary is downloaded or bundled by WinDroid - the
 * user installs the official Magisk APK, same as on a real phone.
 * The helper below only decides which ramdisk to pass to the emulator.
 */

const fs = require('fs');
const path = require('path');

function patchedRamdiskPath(runtimeDir) {
  return path.join(runtimeDir, 'ramdisk-magisk.img');
}

function stockRamdiskPath(runtimeDir) {
  return path.join(runtimeDir, 'ramdisk.img');
}

/**
 * @param {{enabled:boolean, runtimeDir:string}} opts
 * @returns {string[]} emulator launch args, [] when root is off or no patched ramdisk exists
 */
function launchArgs({ enabled, runtimeDir }) {
  if (!enabled || !runtimeDir) return [];
  const patched = patchedRamdiskPath(runtimeDir);
  try {
    if (!fs.statSync(patched).isFile()) return [];
  } catch (_) {
    return [];
  }
  return ['-ramdisk', patched];
}

module.exports = { patchedRamdiskPath, stockRamdiskPath, launchArgs };
