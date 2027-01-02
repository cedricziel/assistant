# Signs a server binary ad hoc, as `mac sign_and_notarize` signs it, and checks
# it in the hardened runtime. Proves the entitlements without a Developer ID.
#
# Usage (macOS): ruby app/fastlane/adhoc_server_check.rb BINARY
require "fileutils"
require "tmpdir"
require_relative "lib/macos_signing"

binary = File.expand_path(ARGV.fetch(0))
root = File.expand_path("../..", __dir__)
check = File.join(root, "scripts/check-server-binary.sh")
run = ->(*command) { system(*command) || abort("failed: #{command.join(" ")}") }

Dir.mktmpdir do |dir|
  app = File.join(dir, "assistant_app.app")
  server = File.join(app, MacosSigning::SERVER_BINARY)
  FileUtils.mkdir_p([File.join(app, "Contents/MacOS"), File.dirname(server)])
  FileUtils.cp("/usr/bin/true", File.join(app, "Contents/MacOS/assistant_app"))
  File.write(File.join(app, "Contents/Info.plist"), <<~PLIST)
    <?xml version="1.0" encoding="UTF-8"?>
    <plist version="1.0"><dict>
      <key>CFBundleExecutable</key><string>assistant_app</string>
      <key>CFBundleIdentifier</key><string>com.cedricziel.assistant.check</string>
    </dict></plist>
  PLIST
  FileUtils.cp(binary, server)
  File.chmod(0o755, server)

  MacosSigning.sign(app, File.join(root, "app/macos/Runner"), "-", check, run)
  run.call("codesign", "--display", "--verbose=2", "--entitlements", "-", server)

  # Without its entitlements the engine must not start; if it does, the
  # exceptions in Server.entitlements are no longer needed.
  run.call("codesign", "--force", "--sign", "-", "--options", "runtime", server)
  abort "the server passed the check without its entitlements" if system(check, server)
  puts "without the entitlements the check fails, as expected"
end
