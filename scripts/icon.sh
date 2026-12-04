#!/bin/sh
# Compiles the app icon (core/icons/horin.icon, an Icon Composer document) into Assets.car.
# macOS 26+ shows a full-size Dock icon only from Assets.car (CFBundleIconName); a plain .icns
# gets shrunk onto a plate. Needs Xcode's actool.
set -e
cd "$(dirname "$0")/../core"
mkdir -p gen/icon
xcrun actool icons/horin.icon --compile gen/icon --platform macosx \
  --minimum-deployment-target 14.0 --app-icon horin --target-device mac \
  --output-partial-info-plist gen/icon/partial.plist >/dev/null
