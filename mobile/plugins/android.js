const { withAndroidManifest, withDangerousMod, withGradleProperties } = require("expo/config-plugins");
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

/** What app.json has no setting for on Android. */
module.exports = (config) => {
  // The engines in modules/office are built for 64-bit ARM alone.
  config = withGradleProperties(config, (made) => {
    const kept = made.modResults.filter((item) => item.key !== "reactNativeArchitectures");
    made.modResults = [...kept, { type: "property", key: "reactNativeArchitectures", value: "arm64-v8a" }];
    return made;
  });
  // `allowBackup` keeps private files out of the cloud. Android still copies them to a new phone unless this says no.
  config = withAndroidManifest(config, (made) => {
    made.modResults.manifest.application[0].$["android:dataExtractionRules"] = "@xml/data_extraction_rules";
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
