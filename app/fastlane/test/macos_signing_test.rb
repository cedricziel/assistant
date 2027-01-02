require "fileutils"
require "minitest/autorun"
require "tmpdir"
require_relative "../lib/macos_signing"

class MacosSigningTest < Minitest::Test
  RUNNER = File.expand_path("../../macos/Runner", __dir__)

  # The sandbox engine needs these in the hardened runtime (design D8 of the
  # sandboxed-code-execution change).
  EXCEPTIONS = %w[
    com.apple.security.cs.allow-unsigned-executable-memory
    com.apple.security.cs.disable-library-validation
  ].freeze

  def with_app
    Dir.mktmpdir do |dir|
      app = File.join(dir, "assistant_app.app")
      executable(app, "Contents/Resources/assistant")
      executable(app, "Contents/Resources/other-tool")
      FileUtils.mkdir_p(File.join(app, "Contents/Frameworks/App.framework"))
      FileUtils.mkdir_p(File.join(app, "Contents/PlugIns/ShareExtension.appex"))
      yield app
    end
  end

  def executable(app, path)
    file = File.join(app, path)
    FileUtils.mkdir_p(File.dirname(file))
    File.write(file, "binary")
    File.chmod(0o755, file)
  end

  def keys(entitlements)
    File.read(File.join(RUNNER, entitlements)).scan(%r{<key>([^<]+)</key>}).flatten
  end

  def test_only_the_server_binary_and_the_app_get_entitlements
    with_app do |app|
      entitled = MacosSigning.plan(app, RUNNER).to_h.compact

      assert_equal(
        {
          "#{app}/Contents/Resources/assistant" => "#{RUNNER}/Server.entitlements",
          app => "#{RUNNER}/Release.entitlements"
        },
        entitled
      )
    end
  end

  def test_nested_code_is_signed_before_the_app
    with_app do |app|
      paths = MacosSigning.plan(app, RUNNER).map(&:first)

      assert_equal app, paths.last
      assert_equal(
        [
          "#{app}/Contents/Frameworks/App.framework",
          "#{app}/Contents/PlugIns/ShareExtension.appex",
          "#{app}/Contents/Resources/assistant",
          "#{app}/Contents/Resources/other-tool"
        ],
        paths[0...-1].sort
      )
    end
  end

  def commands(app, identity)
    run = []
    MacosSigning.sign(app, RUNNER, identity, "check.sh", ->(*command) { run << command })
    run
  end

  def test_the_signed_server_binary_is_checked_last
    with_app do |app|
      run = commands(app, "Developer ID")

      assert_equal ["codesign", "--verify", "--deep", "--strict", app], run[-2]
      assert_equal ["check.sh", "#{app}/Contents/Resources/assistant"], run.last
    end
  end

  def test_everything_is_signed_in_the_hardened_runtime_with_its_entitlements
    with_app do |app|
      signing = commands(app, "Developer ID")[0...-2]

      assert_equal MacosSigning.plan(app, RUNNER).map(&:first), signing.map(&:last)
      signing.each { |command| assert_equal "runtime", command[command.index("--options") + 1] }
      server = signing.find { |command| command.last.end_with?("Resources/assistant") }
      assert_equal "#{RUNNER}/Server.entitlements", server[server.index("--entitlements") + 1]
    end
  end

  def test_only_a_developer_signature_is_timestamped
    with_app do |app|
      assert_includes commands(app, "Developer ID").first, "--timestamp"
      assert commands(app, "-").none? { |command| command.include?("--timestamp") }
    end
  end

  def control(passes)
    signed = []
    verdict = MacosSigning.control("server", "check.sh", ->(*command) { signed << command },
                                   ->(*command) { command == ["check.sh", "server"] && passes })
    [signed, verdict]
  end

  def test_the_control_is_signed_in_the_hardened_runtime_without_entitlements
    signed, = control(false)

    assert_equal [["codesign", "--force", "--sign", "-", "--options", "runtime", "server"]], signed
  end

  def test_a_control_that_fails_proves_the_entitlements
    _, verdict = control(false)

    assert_match "the entitlements are proven", verdict
    refute_match "::warning::", verdict
  end

  def test_a_control_that_passes_is_not_read_as_proof
    _, verdict = control(true)

    assert_match "::warning::", verdict
    assert_match "does not enforce", verdict
    assert_match "NOT proven", verdict
  end

  def test_a_bundle_without_the_server_binary_is_refused
    with_app do |app|
      File.delete("#{app}/Contents/Resources/assistant")

      error = assert_raises(RuntimeError) { MacosSigning.plan(app, RUNNER) }
      assert_match "Contents/Resources/assistant", error.message
    end
  end

  def test_the_server_entitlements_hold_exactly_the_two_exceptions
    assert_equal EXCEPTIONS, keys("Server.entitlements").sort
    assert_equal 2, File.read(File.join(RUNNER, "Server.entitlements")).scan("<true/>").size
  end

  def test_the_app_keeps_neither_exception
    assert_empty keys("Release.entitlements") & EXCEPTIONS
  end
end
