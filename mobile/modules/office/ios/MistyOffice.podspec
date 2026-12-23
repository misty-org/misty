engine = File.join(__dir__, 'MistyOfficeEngine.xcframework')
raise "The engines aren't built yet. Run `npm run engines` in misty/mobile, then try again." unless File.exist?(engine)

Pod::Spec.new do |s|
  s.name = 'MistyOffice'
  s.version = '0.1.0'
  s.summary = "Misty's Docs, Sheets and Slides engines on the phone."
  s.license = 'AGPL-3.0-or-later'
  s.author = 'Misty'
  s.homepage = 'https://github.com/misty-org/misty'
  s.source = { git: '' }
  s.platforms = { ios: '16.4' }
  s.swift_version = '5.9'
  s.static_framework = true
  s.dependency 'ExpoModulesCore'
  s.source_files = '*.swift'
  s.vendored_frameworks = 'MistyOfficeEngine.xcframework'
  s.frameworks = 'PDFKit'
end
