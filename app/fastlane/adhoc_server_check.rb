# Signs a server binary ad hoc, as `mac sign_and_notarize` signs it, and checks
# the signed copy. A control without entitlements then says whether this machine
# enforces the hardened runtime: only then does the pass prove the entitlements.
#
# Usage (macOS): ruby app/fastlane/adhoc_server_check.rb BINARY [KEEP_DIR]
#
# KEEP_DIR receives the signed server, with and without its entitlements, to run
# on a Mac that enforces them.
require "fileutils"
require "tmpdir"
require_relative "lib/macos_signing"

binary = File.expand_path(ARGV.fetch(0))
keep = ARGV[1] && File.expand_path(ARGV[1])
root = File.expand_path("../..", __dir__)
check = File.join(root, "scripts/check-server-binary.sh")
run = ->(*command) { system(*command) || abort("failed: #{command.join(" ")}") }
keep_as = lambda do |server, name|
  next unless keep

  FileUtils.mkdir_p(keep)
  FileUtils.cp(server, File.join(keep, name), preserve: true)
end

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

  system("csrutil", "status")
  MacosSigning.sign(app, File.join(root, "app/macos/Runner"), "-", check, run)
  run.call("codesign", "--display", "--verbose=2", "--entitlements", "-", server)
  keep_as.call(server, "assistant-with-entitlements")

  puts MacosSigning.control(server, check, run, ->(*command) { system(*command) })
  keep_as.call(server, "assistant-without-entitlements")
end
