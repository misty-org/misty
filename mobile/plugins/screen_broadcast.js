const { withEntitlementsPlist, withInfoPlist, withXcodeProject } = require("expo/config-plugins");
const { copyFileSync, mkdirSync, writeFileSync } = require("node:fs");
const path = require("node:path");

const target = "BroadcastExtension";
const sources = ["SampleHandler.swift", "PictureSender.swift"];
const groupKey = "com.apple.security.application-groups";

const plist = (entries) => `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
${entries}
</dict>
</plist>
`;

const info = (group) =>
  plist(`  <key>CFBundleDisplayName</key>
  <string>Misty</string>
  <key>CFBundleExecutable</key>
  <string>$(EXECUTABLE_NAME)</string>
  <key>CFBundleIdentifier</key>
  <string>$(PRODUCT_BUNDLE_IDENTIFIER)</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>$(PRODUCT_NAME)</string>
  <key>CFBundlePackageType</key>
  <string>$(PRODUCT_BUNDLE_PACKAGE_TYPE)</string>
  <key>CFBundleShortVersionString</key>
  <string>$(MARKETING_VERSION)</string>
  <key>CFBundleVersion</key>
  <string>$(CURRENT_PROJECT_VERSION)</string>
  <key>RTCAppGroupIdentifier</key>
  <string>${group}</string>
  <key>NSExtension</key>
  <dict>
    <key>NSExtensionPointIdentifier</key>
    <string>com.apple.broadcast-services-upload</string>
    <key>NSExtensionPrincipalClass</key>
    <string>$(PRODUCT_MODULE_NAME).SampleHandler</string>
    <key>RPBroadcastProcessMode</key>
    <string>RPBroadcastProcessModeSampleBuffer</string>
  </dict>`);

/** The part of Misty that records the screen for a call. iOS lets only an app of its own inside the app do that. */
module.exports = (config) => {
  const app = config.ios.bundleIdentifier;
  const group = `group.${app}`;
  config = withInfoPlist(config, (made) => {
    // The call's video part looks for the shared folder under this name.
    made.modResults.RTCAppGroupIdentifier = group;
    return made;
  });
  config = withEntitlementsPlist(config, (made) => {
    made.modResults[groupKey] = [...new Set([...(made.modResults[groupKey] ?? []), group])];
    return made;
  });
  return withXcodeProject(config, (made) => {
    const project = made.modResults;
    const folder = path.join(made.modRequest.platformProjectRoot, target);
    mkdirSync(folder, { recursive: true });
    for (const name of sources) copyFileSync(path.join(__dirname, "screen_broadcast", name), path.join(folder, name));
    writeFileSync(path.join(folder, `${target}-Info.plist`), info(group));
    writeFileSync(path.join(folder, `${target}.entitlements`), plist(`  <key>${groupKey}</key>\n  <array>\n    <string>${group}</string>\n  </array>`));
    if (project.pbxTargetByName(target)) return made;

    // Without these sections the project can't note that the app waits for the new part.
    project.hash.project.objects.PBXTargetDependency ??= {};
    project.hash.project.objects.PBXContainerItemProxy ??= {};
    const { uuid } = project.addTarget(target, "app_extension", target, `${app}.broadcast`);
    project.addBuildPhase(sources, "PBXSourcesBuildPhase", "Sources", uuid);
    project.addBuildPhase([], "PBXFrameworksBuildPhase", "Frameworks", uuid);
    project.addBuildPhase([], "PBXResourcesBuildPhase", "Resources", uuid);
    const files = project.addPbxGroup([...sources, `${target}-Info.plist`, `${target}.entitlements`], target, target);
    project.addToPbxGroup(files.uuid, project.getFirstProject().firstProject.mainGroup);
    for (const configuration of Object.values(project.pbxXCBuildConfigurationSection())) {
      const settings = configuration.buildSettings;
      if (settings?.PRODUCT_NAME !== `"${target}"`) continue;
      Object.assign(settings, {
        APPLICATION_EXTENSION_API_ONLY: "YES",
        CODE_SIGN_ENTITLEMENTS: `"${target}/${target}.entitlements"`,
        CODE_SIGN_STYLE: "Automatic",
        CURRENT_PROJECT_VERSION: `"${config.ios.buildNumber ?? "1"}"`,
        IPHONEOS_DEPLOYMENT_TARGET: "16.4",
        MARKETING_VERSION: `"${config.version}"`,
        SWIFT_VERSION: "5.0",
        TARGETED_DEVICE_FAMILY: '"1,2"',
      });
    }
    return made;
  });
};
