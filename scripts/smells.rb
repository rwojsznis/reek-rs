# Prints the smells the gem finds in each file, one JSON object per line:
#   {"path": "...", "smells": [...]}   or   {"path": "...", "error": "..."}
#
# Uses Reek::Examiner with the default configuration (plus UnusedPrivateMethod
# under --all), so no .reek.yml in the current directory leaks in. Files are
# read in one process: per-file startup would dominate a large corpus.
#
# Usage: ruby -I<reek>/lib scripts/smells.rb [--all] [--smell Name,...] FILE... (or - to read paths from stdin)
require 'reek'
require 'json'

smells = []
if (i = ARGV.index('--smell'))
  smells = ARGV[i + 1].split(',')
  ARGV.slice!(i, 2)
end
enable_all = ARGV.delete('--all')
paths = ARGV == ['-'] ? $stdin.each_line.map(&:chomp) : ARGV
config = if enable_all
           # UnusedPrivateMethod is the one detector disabled by default.
           Reek::Configuration::AppConfiguration.from_hash(
             'detectors' => { 'UnusedPrivateMethod' => { 'enabled' => true } })
         else
           Reek::Configuration::AppConfiguration.default
         end
paths.each do |path|
  begin
    examiner = Reek::Examiner.new(Pathname.new(path), filter_by_smells: smells, configuration: config)
    puts JSON.generate({ path: path, smells: examiner.smells.map(&:to_hash) })
  rescue StandardError => e
    puts JSON.generate({ path: path, error: e.class.name })
  end
  $stdout.flush
end
