const { withAndroidManifest, withDangerousMod, withGradleProperties, withProjectBuildGradle } = require("expo/config-plugins");
const { mkdirSync, writeFileSync } = require("node:fs");
const path = require("node:path");

const places = ["root", "file", "database", "sharedpref", "external"].map((domain) => `    <exclude domain="${domain}" path="."/>\n`).join("");
const nothing = `<?xml version="1.0" encoding="utf-8"?>
<data-extraction-rules>
  <cloud-backup>
${places}  </cloud-backup>
  <device-transfer>
${places}  </device-transfer>
</data-extraction-rules>
`;

const checker = "https://github.com/rustls/rustls-platform-verifier/raw/maven-archive/android-release-support/maven/";

/** What app.json has no setting for on Android. */
module.exports = (config) => {
  // The engines in modules/office are built for 64-bit ARM alone.
  config = withGradleProperties(config, (made) => {
    const kept = made.modResults.filter((item) => item.key !== "reactNativeArchitectures");
    made.modResults = [...kept, { type: "property", key: "reactNativeArchitectures", value: "arm64-v8a" }];
    return made;
  });
  // Where the sign-in engine's certificate check for Android comes from: see modules/session/android/build.gradle.
  config = withProjectBuildGradle(config, (made) => {
    if (!made.modResults.contents.includes(checker))
      made.modResults.contents += `
allprojects {
  repositories {
    maven {
      url = "${checker}"
      content { includeGroup("org.rustls") }
    }
  }
}
`;
    return made;
  });
  // `allowBackup` keeps private files out of the cloud. Android still copies them to a new phone unless this says no.
  config = withAndroidManifest(config, (made) => {
    made.modResults.manifest.application[0].$["android:dataExtractionRules"] = "@xml/data_extraction_rules";
    // A call's picture stays over other apps.
    const main = made.modResults.manifest.application[0].activity.find((item) => item.$["android:name"] === ".MainActivity");
    main.$["android:supportsPictureInPicture"] = "true";
    main.$["android:configChanges"] = [...new Set([...(main.$["android:configChanges"] ?? "").split("|").filter(Boolean), "screenSize", "smallestScreenSize", "screenLayout", "orientation"])].join("|");
    // Photos on older phones. Newer ones ask for photos by themselves, and Misty never sees other files.
    const { manifest } = made.modResults;
    const asked = (manifest["uses-permission"] ??= []);
    for (const [name, last] of [["READ", "32"], ["WRITE", "28"]]) {
      const permission = `android.permission.${name}_EXTERNAL_STORAGE`;
      let item = asked.find((known) => known.$["android:name"] === permission);
      if (!item) asked.push((item = { $: { "android:name": permission } }));
      Object.assign(item.$, { "android:maxSdkVersion": last, "tools:replace": "android:maxSdkVersion" });
    }
    manifest.$["xmlns:tools"] = "http://schemas.android.com/tools";
    return made;
  });
  return withDangerousMod(config, [
    "android",
    (made) => {
      const folder = path.join(made.modRequest.platformProjectRoot, "app/src/main/res/xml");
      mkdirSync(folder, { recursive: true });
      writeFileSync(path.join(folder, "data_extraction_rules.xml"), nothing);
      return made;
    },
  ]);
};
