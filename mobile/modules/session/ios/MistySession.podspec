engine = File.join(__dir__, 'MistySessionEngine.xcframework')
raise "The sign-in engine isn't built yet. Run `node modules/session/engine/build.mjs` in misty/mobile, then try again." unless File.exist?(engine)

Pod::Spec.new do |s|
  s.name = 'MistySession'
  s.version = '0.1.0'
  s.summary = 'Signs the phone in to Misty, and lets Misty notify it.'
  s.license = 'AGPL-3.0-or-later'
  s.author = 'Misty'
  s.homepage = 'https://github.com/misty-org/misty'
  s.source = { git: '' }
  s.platforms = { ios: '16.4' }
  s.swift_version = '5.9'
  s.static_framework = true
  s.dependency 'ExpoModulesCore'
  s.source_files = '*.swift'
  s.vendored_frameworks = 'MistySessionEngine.xcframework'
  s.frameworks = 'LocalAuthentication', 'SafariServices', 'Security', 'UserNotifications'
end
