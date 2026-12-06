'use strict';
/**
 * WinDroid: Play Store by default.
 *
 * ApkStart defaults to the AOSP system image and only switches to the
 * Google Play x86_64 image for ARM compatibility. WinDroid flips that:
 * the Google Play image is the default, AOSP is the fallback.
 *
 * Drop-in: in ApkStart's provision / engine code, the system image
 * selection should call `defaultSystemImage()` instead of hard-coding
 * the AOSP image. The Play image is the same one ApkStart already
 * downloads from dl.google.com - no new download source, no piracy,
 * the user still signs in with their own Google account and registers
 * the device ID at google.com/android/uncertified/ when asked.
 */

const PLAY_IMAGE = {
  id: 'google_apis_playstore_x86_64',
  api: 34,
  label: 'Android 14 (API 34) Google Play x86_64',
  source: 'dl.google.com',
  hasPlayStore: true,
  hasGms: true,
};

const AOSP_IMAGE = {
  id: 'google_apis_x86_64',
  api: 34,
  label: 'Android 14 (API 34) AOSP x86_64',
  source: 'dl.google.com',
  hasPlayStore: false,
  hasGms: false,
};

function defaultSystemImage() {
  return PLAY_IMAGE;
}

function fallbackSystemImage() {
  return AOSP_IMAGE;
}

module.exports = { PLAY_IMAGE, AOSP_IMAGE, defaultSystemImage, fallbackSystemImage };
