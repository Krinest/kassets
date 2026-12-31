// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace Kassets.Tests
{
    // The journal of an export, on a small project in the temporary folder. The export is one of these
    // tests: it writes as the package does, in the order of its calls. It is stopped by an exception
    // after each write, those of the journal too, and in the middle of each file.
    public static class JournalTests
    {
        const string Model = "Assets/Kassets/lamp.fbx";
        const string Steel = "Assets/Kassets/steel.mat";
        const string Moved = "Assets/Kassets/Materials/steel.mat";
        const string Base = "Assets/Kassets/Bases/lamp.base.prefab";
        const string Mine = "Assets/Prefabs/mine.prefab";

        // The editor that stops. It is no error of the disk.
        sealed class Stopped : Exception { }

        static void With(Action<string> test)
        {
            var root = Path.Combine(Path.GetTempPath(), "kassets-journal-" + Guid.NewGuid().ToString("N"));
            try
            {
                foreach (var file in new[] { Model, Steel, Mine })
                {
                    Directory.CreateDirectory(Path.GetDirectoryName(Path.Combine(root, file)));
                    File.WriteAllText(Path.Combine(root, file), "the first " + file);
                    File.WriteAllText(Path.Combine(root, file + ".meta"), "the first .meta of " + file);
                }
                Directory.CreateDirectory(Path.Combine(root, "Assets/Kassets/Materials"));
                test(root);
            }
            finally
            {
                Journal.Hook = null;
                Journal.Clock = () => DateTime.UtcNow;
                if (Directory.Exists(root)) Directory.Delete(root, true);
            }
        }

        // Every folder and every file of the project, with what it holds.
        static string All(string root) =>
            string.Join("\n", Directory.GetFileSystemEntries(root, "*", SearchOption.AllDirectories).OrderBy(p => p, StringComparer.Ordinal)
                .Select(p => p.Substring(root.Length + 1) + (File.Exists(p) ? ": " + File.ReadAllText(p) : "/")));

        static string JournalOf(string root) => Path.Combine(root, "Kassets", "Recovery", "journal");

        static void Put(string root, string path, string text)
        {
            var full = Path.Combine(root, path);
            File.WriteAllText(full, text.Substring(0, text.Length / 2));
            Journal.Hook?.Invoke("write");
            File.WriteAllText(full, text);
            Journal.Hook?.Invoke("write");
        }

        static void Work(string root, Journal journal)
        {
            // A model that changes.
            journal.Before(Model + ".meta", Model);
            Put(root, Model, "the second model");
            journal.After();
            // A new folder, and a new file in it, written twice.
            journal.Before("Assets/Kassets/Bases.meta", "Assets/Kassets/Bases");
            Directory.CreateDirectory(Path.Combine(root, "Assets/Kassets/Bases"));
            Journal.Hook?.Invoke("write");
            Put(root, "Assets/Kassets/Bases.meta", "the .meta of a folder");
            journal.After();
            journal.Before(Base + ".meta", Base);
            Put(root, Base, "a new base");
            Put(root, Base + ".meta", "a new .meta");
            journal.After();
            journal.Before(Base + ".meta", Base);
            Put(root, Base, "a new base, with its ids");
            journal.After();
            // A file that is moved is one that goes and one that comes.
            journal.Before(Steel, Moved);
            File.Move(Path.Combine(root, Steel), Path.Combine(root, Moved));
            Journal.Hook?.Invoke("write");
            journal.After();
            // The .meta of the model, whose bytes were kept above.
            journal.Before(Model + ".meta");
            Put(root, Model + ".meta", "the second .meta");
            journal.After();
        }

        static Action<string> StopAt(int at)
        {
            var writes = 0;
            return _ =>
            {
                if (++writes == at) throw new Stopped();
            };
        }

        // The whole work, then the editor stops before the export is ended.
        static void Leave(string root)
        {
            using (var journal = new Journal(root)) Work(root, journal);
        }

        static string Refused(string root)
        {
            try
            {
                Journal.Recover(root);
            }
            catch (Build.Error e)
            {
                return e.Message;
            }
            throw new Exception("the recovery went to its end");
        }

        public static void an_export_stopped_after_each_write_is_put_back()
        {
            var stops = 0;
            for (var ended = false; !ended; )
                With(root =>
                {
                    var before = All(root);
                    var worked = false;
                    Journal.Hook = StopAt(stops + 1);
                    try
                    {
                        using (var journal = new Journal(root))
                        {
                            Work(root, journal);
                            worked = true;
                            journal.End();
                        }
                        ended = true;
                    }
                    catch (Stopped)
                    {
                        stops++;
                    }
                    Journal.Hook = null;
                    // The export went to its end once its journal says so, and when it is taken away.
                    var done = worked && (!File.Exists(JournalOf(root)) || File.ReadAllText(JournalOf(root)).EndsWith("{\"done\":true}\n"));

                    Journal.Recover(root);

                    Check.That(!Directory.Exists(Path.Combine(root, "Kassets")), "stop " + stops + ": the journal is taken away");
                    if (done) Check.That(All(root).Contains("the second model") && All(root).Contains("with its ids") && !All(root).Contains("Kassets/Recovery"), "stop " + stops + ": the export is whole");
                    else Check.Equal(before, All(root), "stop " + stops + ": the project");
                });
            Check.That(stops > 30, "only " + stops + " writes");
        }

        public static void a_recovery_that_is_stopped_starts_again()
        {
            var stops = 0;
            for (var ended = false; !ended; )
                With(root =>
                {
                    var before = All(root);
                    Leave(root);
                    Journal.Hook = StopAt(stops + 1);
                    try
                    {
                        Journal.Recover(root);
                        ended = true;
                    }
                    catch (Stopped)
                    {
                        stops++;
                    }
                    Journal.Hook = null;

                    Journal.Recover(root);

                    Check.Equal(before, All(root), "stop " + stops + ": the project");
                });
            Check.That(stops >= 8, "only " + stops + " writes");

            // Stopped each time after one more write.
            With(root =>
            {
                var before = All(root);
                Leave(root);
                for (var times = 0; ; times++)
                {
                    Check.That(times < 100, "it never ends");
                    Journal.Hook = StopAt(1);
                    try
                    {
                        Journal.Recover(root);
                        break;
                    }
                    catch (Stopped) { }
                }
                Check.Equal(before, All(root), "the project");
            });
        }

        // Stopped in the middle of a file, whose end no line says: the recovery that is stopped in its turn
        // still knows it.
        public static void a_recovery_of_a_file_half_written_starts_again()
        {
            var stops = 0;
            for (var ended = false; !ended; )
                With(root =>
                {
                    var before = All(root);
                    using (var journal = new Journal(root))
                    {
                        journal.Before(Model + ".meta", Model);
                        File.WriteAllText(Path.Combine(root, Model), "half of");
                    }
                    Journal.Hook = StopAt(stops + 1);
                    try
                    {
                        Journal.Recover(root);
                        ended = true;
                    }
                    catch (Stopped)
                    {
                        stops++;
                    }
                    Journal.Hook = null;

                    Journal.Recover(root);

                    Check.Equal(before, All(root), "stop " + stops + ": the project");
                });
            Check.That(stops >= 3, "only " + stops + " writes");
        }

        public static void a_file_that_git_changed_since_is_not_written_over()
        {
            With(root =>
            {
                var before = All(root);
                Leave(root);
                File.WriteAllText(Path.Combine(root, Model), "the one of another branch");

                var message = Refused(root);

                Check.That(message.Contains(Model + " was changed") && message.Contains("Git") && message.Contains("Kassets/Recovery"), message);
                // Git may not have what was there before: the copy is named.
                Check.That(message.Contains(".before is that of " + Model), message);
                Check.Equal("the one of another branch", File.ReadAllText(Path.Combine(root, Model)), "the file");
                Check.That(File.Exists(JournalOf(root)), "the journal stays");
                Check.Equal(message, Refused(root), "asked again at the next start");

                // The file put back as it was before the export: the recovery goes to its end.
                File.WriteAllText(Path.Combine(root, Model), "the first " + Model);
                Journal.Recover(root);
                Check.Equal(before, All(root), "the project");
            });
        }

        public static void a_recovery_that_stops_names_what_is_not_put_back()
        {
            With(root =>
            {
                Leave(root);
                File.WriteAllText(Path.Combine(root, Base), "somebody's");

                var message = Refused(root);

                Check.That(message.Contains(Base + " was changed") && message.Contains("not put back yet: " + Model), message);
                Check.That(!message.Contains(Steel) && !message.Contains(Mine), "neither what is back nor what was not written: " + message);
            });
        }

        // On Windows, a replacement that fails halfway can leave the copy only.
        public static void the_copy_of_a_file_that_is_gone_is_named()
        {
            With(root =>
            {
                var before = All(root);
                Leave(root);
                File.Delete(Path.Combine(root, Model));

                var message = Refused(root);

                Check.That(message.Contains(Model + " is not there any more") && message.Contains("Kassets/Recovery/2.before"), message);

                // What the message says to do.
                File.Move(Path.Combine(root, "Kassets", "Recovery", "2.before"), Path.Combine(root, Model));
                Journal.Recover(root);
                Check.Equal(before, All(root), "the project");
            });
        }

        // Two files that another program holds: the names are said all the same.
        public static void a_file_that_cannot_be_read_is_named_as_not_put_back()
        {
            With(root =>
            {
                Leave(root);
                using (new FileStream(Path.Combine(root, Base), FileMode.Open, FileAccess.ReadWrite, FileShare.None))
                using (new FileStream(Path.Combine(root, Model), FileMode.Open, FileAccess.ReadWrite, FileShare.None))
                {
                    var message = Refused(root);

                    Check.That(message.Contains(Base + " cannot be"), message);
                    Check.That(message.Contains("not put back yet: " + Model + ".meta, " + Model + ", "), message);
                }
            });
        }

        public static void a_folder_that_holds_something_else_is_not_taken_away()
        {
            With(root =>
            {
                Leave(root);
                File.WriteAllText(Path.Combine(root, "Assets/Kassets/Bases/other.txt"), "somebody's");

                var message = Refused(root);

                Check.That(message.Contains("Assets/Kassets/Bases holds"), message);
                Check.That(File.Exists(Path.Combine(root, "Assets/Kassets/Bases/other.txt")), "the file stays");
            });
        }

        // The export was stopped in the middle of a file, whose state it could not say: the time of the
        // file tells that somebody wrote it later.
        public static void a_file_written_long_after_the_stop_is_not_written_over()
        {
            With(root =>
            {
                using (var journal = new Journal(root))
                {
                    journal.Before(Model);
                    Put(root, Model, "half of a model");
                }
                File.SetLastWriteTimeUtc(Path.Combine(root, Model), File.GetLastWriteTimeUtc(JournalOf(root)).AddHours(1));

                Check.That(Refused(root).Contains(Model + " was changed"), "it is named");
                Check.Equal("half of a model", File.ReadAllText(Path.Combine(root, Model)), "the file");
            });
        }

        // Between the line of the file, less what a coarse disk rounds, and a minute after the last line.
        public static void a_file_is_of_the_export_by_the_times_of_the_lines()
        {
            var start = new DateTime(2026, 1, 2, 3, 4, 5, DateTimeKind.Utc);
            foreach (var (seconds, back) in new[] { (-3, false), (-1, true), (0, true), (89, true), (149, true), (151, false) })
                With(root =>
                {
                    var before = All(root);
                    Journal.Clock = () => start;
                    using (var journal = new Journal(root))
                    {
                        journal.Before(Model + ".meta", Model);
                        Put(root, Model, "half of a model");
                        // The import took long, and the export was stopped between its two last lines.
                        Journal.Clock = () => start.AddSeconds(90);
                        Journal.Hook = what =>
                        {
                            if (what == "line") throw new Stopped();
                        };
                        try
                        {
                            journal.After();
                        }
                        catch (Stopped) { }
                        Journal.Hook = null;
                    }
                    File.SetLastWriteTimeUtc(Path.Combine(root, Model), start.AddSeconds(seconds));

                    if (!back)
                    {
                        Check.That(Refused(root).Contains(Model + " was changed"), seconds + " seconds after its line: it is named");
                        Check.Equal("half of a model", File.ReadAllText(Path.Combine(root, Model)), seconds + " seconds after its line: the file");
                        return;
                    }
                    Journal.Recover(root);
                    Check.Equal(before, All(root), seconds + " seconds after its line: the project");
                });
        }

        // A copy that does not keep the times gives one time to the file and to the journal.
        public static void a_file_of_somebody_in_a_copied_project_is_not_written_over()
        {
            With(root =>
            {
                Journal.Clock = () => DateTime.UtcNow.AddHours(-3);
                using (var journal = new Journal(root)) journal.Before(Model);
                File.WriteAllText(Path.Combine(root, Model), "somebody's");
                var copied = DateTime.UtcNow;
                File.SetLastWriteTimeUtc(Path.Combine(root, Model), copied);
                File.SetLastWriteTimeUtc(JournalOf(root), copied);

                Check.That(Refused(root).Contains(Model + " was changed"), "it is named");
                Check.Equal("somebody's", File.ReadAllText(Path.Combine(root, Model)), "the file");
            });
        }

        // Stopped before Unity made the .meta of a new file: Unity makes it at its start, before the recovery.
        public static void a_meta_made_at_the_next_start_goes_with_its_file()
        {
            With(root =>
            {
                var before = All(root);
                using (var journal = new Journal(root))
                {
                    journal.Before(Moved + ".meta", Moved);
                    Put(root, Moved, "a new material");
                }
                File.WriteAllText(Path.Combine(root, Moved + ".meta"), "made by Unity");
                File.SetLastWriteTimeUtc(Path.Combine(root, Moved + ".meta"), File.GetLastWriteTimeUtc(JournalOf(root)).AddHours(1));

                Journal.Recover(root);

                Check.Equal(before, All(root), "the project");
            });
        }

        public static void only_what_is_about_to_change_is_copied()
        {
            With(root =>
            {
                Leave(root);

                var folder = Path.Combine(root, "Kassets", "Recovery");
                var copies = Directory.GetFiles(folder).Where(f => Path.GetFileName(f) != "journal" && Path.GetFileName(f) != ".gitignore")
                    .Select(File.ReadAllText).OrderBy(t => t, StringComparer.Ordinal);
                Check.Equal(string.Join("\n", "the first .meta of " + Model, "the first " + Model, "the first " + Steel), string.Join("\n", copies), "the copies, one for each file");
                Check.Equal("*\n", File.ReadAllText(Path.Combine(folder, ".gitignore")), "Git keeps nothing of it");
            });
            With(root =>
            {
                new Journal(root).Run(() => Check.That(!Directory.Exists(Path.Combine(root, "Kassets")), "no journal before the first write"));
                Check.That(!Directory.Exists(Path.Combine(root, "Kassets")), "an export that changes nothing makes no journal");
            });
        }

        // Once the journal is taken away, nothing tells that a file is empty after the power was cut.
        public static void what_the_export_left_is_on_the_disk_before_its_line()
        {
            With(root =>
            {
                using (var journal = new Journal(root))
                {
                    journal.Before(Moved + ".meta", Moved);
                    Put(root, Moved, "a new material");
                    var said = new List<string>();
                    Journal.Hook = said.Add;
                    journal.After();
                    // The .meta was not made: there is nothing to flush.
                    Check.Equal("line flush line", string.Join(" ", said), "what After does");
                }
            });
        }

        // The disk is full at one write, and stays so: nothing more can be written, not even a copy.
        public static void a_full_disk_leaves_the_project_as_it_was()
        {
            var full = 0;
            for (var ended = false; !ended; )
                With(root =>
                {
                    var before = All(root);
                    var writes = 0;
                    Journal.Hook = what =>
                    {
                        if ((what == "copy" || what == "line" || what == "write") && ++writes > full) throw new IOException("the disk is full");
                    };
                    try
                    {
                        var journal = new Journal(root);
                        journal.Run(() => Work(root, journal));
                        ended = true;
                    }
                    catch (IOException e)
                    {
                        Check.Equal("the disk is full", e.Message, "the error is the one of the disk");
                        Check.Equal(before, All(root), "full after " + full + " writes: the project");
                        full++;
                    }
                });
            Check.That(full > 30, "only " + full + " writes");
        }

        // A disk that is full has no room for a second copy: each one goes back itself.
        public static void a_recovery_takes_no_room_on_the_disk()
        {
            With(root =>
            {
                Leave(root);
                int Copies() => Directory.GetFiles(Path.Combine(root, "Kassets", "Recovery"), "*.before").Length;
                Check.Equal(3, Copies(), "every copied file was changed");
                var left = -1;
                // The first one comes before anything is cleared.
                Journal.Hook = what =>
                {
                    if (what == "clear" && left < 0) left = Copies();
                };
                Journal.Recover(root);
                Check.Equal(0, left, "the copies that are left once all is back");
            });
        }

        public static void an_error_that_cannot_be_put_back_is_said_with_the_files()
        {
            With(root =>
            {
                var journal = new Journal(root);
                try
                {
                    journal.Run(() =>
                    {
                        Work(root, journal);
                        File.WriteAllText(Path.Combine(root, Model), "somebody's");
                        throw new IOException("the disk is full");
                    });
                }
                catch (Build.Error e)
                {
                    Check.That(e.Message.Contains("the disk is full") && e.Message.Contains(Model + " was changed"), e.Message);
                    return;
                }
                throw new Exception("nothing was said");
            });
        }

        // As those of Perforce, before they are checked out.
        public static void a_file_that_is_read_only_stops_the_export()
        {
            // One of the first step, which does not change in it, and one of a later step.
            foreach (var file in new[] { Model + ".meta", Steel })
                With(root =>
                {
                    var before = All(root);
                    var full = Path.Combine(root, file);
                    File.SetAttributes(full, FileAttributes.ReadOnly);
                    var said = "";
                    try
                    {
                        var journal = new Journal(root);
                        journal.Run(() => Work(root, journal));
                    }
                    catch (Build.Error e)
                    {
                        said = e.Message;
                    }
                    var kept = (File.GetAttributes(full) & FileAttributes.ReadOnly) != 0;
                    // Windows takes away no folder that holds a file that is read-only.
                    File.SetAttributes(full, FileAttributes.Normal);

                    Check.That(said.Contains(file + "\" is read-only"), "it is named: " + said);
                    Check.That(kept, file + " is still read-only");
                    Check.Equal(before, All(root), file + ": the project");
                });
        }

        // The file that a line is about is touched after the line is whole.
        public static void a_line_cut_in_two_was_not_written()
        {
            for (var cut = 0; ; cut++)
            {
                var last = false;
                With(root =>
                {
                    var before = All(root);
                    using (var journal = new Journal(root)) journal.Before(Model);
                    var bytes = File.ReadAllBytes(JournalOf(root));
                    last = cut == bytes.Length;
                    if (last) File.WriteAllText(Path.Combine(root, Model), "half of");
                    File.WriteAllBytes(JournalOf(root), bytes.Take(cut).ToArray());

                    Journal.Recover(root);

                    Check.Equal(before, All(root), "cut after " + cut + " bytes: the project");
                });
                if (last) return;
            }
        }

        // A power cut may leave the end of what was not flushed without what comes before it: zeros are there.
        public static void lines_that_the_disk_lost_were_not_written()
        {
            var length = 0;
            for (var from = 1; ; from += 7)
            {
                With(root =>
                {
                    var before = All(root);
                    using (var journal = new Journal(root)) journal.Before(Model, Model + ".meta");
                    var bytes = File.ReadAllBytes(JournalOf(root));
                    length = bytes.Length;
                    for (var i = from; i < Math.Min(from + 40, length - 1); i++) bytes[i] = 0;
                    File.WriteAllBytes(JournalOf(root), bytes);

                    Journal.Recover(root);

                    Check.Equal(before, All(root), "zeros from byte " + from + ": the project");
                });
                if (from + 7 >= length - 1) return;
            }
        }

        // Another program holds the journal when the export takes it away, or the power goes just before.
        public static void an_export_that_went_to_its_end_is_not_put_back()
        {
            With(root =>
            {
                byte[] held = null;
                Journal.Hook = what =>
                {
                    if (what == "done") held = File.ReadAllBytes(JournalOf(root));
                };
                var journal = new Journal(root);
                journal.Run(() => Work(root, journal));
                Journal.Hook = null;
                var after = All(root);
                Directory.CreateDirectory(Path.GetDirectoryName(JournalOf(root)));
                File.WriteAllBytes(JournalOf(root), held);

                var back = new List<string>();
                Journal.Recover(root, back);

                Check.Equal(0, back.Count, "what is put back");
                Check.Equal(after, All(root), "the project");
            });
        }

        // Unity is to read them again, though the rest waits.
        public static void a_recovery_that_stops_gives_what_it_put_back()
        {
            With(root =>
            {
                Leave(root);
                File.WriteAllText(Path.Combine(root, Model), "somebody's");
                var back = new List<string>();
                try
                {
                    Journal.Recover(root, back);
                }
                catch (Build.Error)
                {
                    Check.That(back.Contains(Steel) && back.Contains(Base) && !back.Contains(Model), "it gives " + string.Join(", ", back));
                    return;
                }
                throw new Exception("the recovery went to its end");
            });
        }

        public static void a_copy_that_changed_is_not_put_back()
        {
            With(root =>
            {
                Leave(root);
                foreach (var copy in Directory.GetFiles(Path.Combine(root, "Kassets", "Recovery")).Where(f => char.IsDigit(Path.GetFileName(f)[0])))
                    File.AppendAllText(copy, "!");

                Check.That(Refused(root).Contains("its copy"), "it is said");
                Check.Equal("the second .meta", File.ReadAllText(Path.Combine(root, Model + ".meta")), "the file");
            });
        }

        // The folder may be there before the package: what somebody put in it stays, and stops no export.
        public static void what_somebody_put_in_the_folder_of_the_recovery_stays()
        {
            With(root =>
            {
                foreach (var file in new[] { ".gitignore", "notes.txt", "1", "one.before", "old/1.before" })
                {
                    var full = Path.Combine(root, "Kassets", "Recovery", file);
                    Directory.CreateDirectory(Path.GetDirectoryName(full));
                    File.WriteAllText(full, "somebody's " + file);
                }
                var before = All(root);
                var somebodys = All(Path.Combine(root, "Kassets"));

                Journal.Recover(root);
                Check.Equal(before, All(root), "a recovery without a journal");

                Leave(root);
                Journal.Recover(root);
                Check.Equal(before, All(root), "an export that is put back");

                var journal = new Journal(root);
                journal.Run(() => Work(root, journal));
                Check.That(All(root).Contains("the second model"), "the export goes to its end");
                Check.Equal(somebodys, All(Path.Combine(root, "Kassets")), "an export that ends well");
            });
        }

        // The recovery was stopped after it took the journal away.
        public static void what_is_left_without_its_journal_is_taken_away()
        {
            With(root =>
            {
                var before = All(root);
                var folder = Path.Combine(root, "Kassets", "Recovery");
                Directory.CreateDirectory(folder);
                foreach (var copy in new[] { "0.before", "1.before", "12.before" }) File.WriteAllText(Path.Combine(folder, copy), "a copy");
                File.WriteAllText(Path.Combine(folder, ".gitignore"), "*\n");

                Journal.Recover(root);

                Check.Equal(before, All(root), "the project");
            });
        }

        public static void a_folder_of_the_recovery_that_is_a_link_is_refused()
        {
            foreach (var link in new[] { "Kassets", "Kassets/Recovery" })
                With(root =>
                {
                    var elsewhere = Path.Combine(root, "elsewhere");
                    Write(elsewhere, "{\"kassets_recovery\":1}\n");
                    File.WriteAllText(Path.Combine(elsewhere, "Kassets", "Recovery", "1.before"), "somebody's");
                    if (link != "Kassets") Directory.CreateDirectory(Path.Combine(root, "Kassets"));
                    Directory.CreateSymbolicLink(Path.Combine(root, link), Path.Combine(elsewhere, link));
                    var before = All(root);

                    Check.That(Refused(root).Contains("goes through a link"), link + ": the recovery");
                    Check.Equal(before, All(root), link + ": nothing is taken away");

                    File.Delete(JournalOf(elsewhere));
                    before = All(root);
                    try
                    {
                        using (var journal = new Journal(root)) journal.Before(Model);
                    }
                    catch (Build.Error e)
                    {
                        Check.That(e.Message.Contains("goes through a link"), e.Message);
                        Check.Equal(before, All(root), link + ": nothing is written");
                        return;
                    }
                    throw new Exception(link + ": a journal was made through the link");
                });
        }

        // A first line that is cut is the start of the one that the package writes.
        public static void a_file_of_somebody_named_as_the_journal_is_left()
        {
            With(root =>
            {
                Write(root, "notes without the end of a line");
                var before = All(root);

                Check.That(Refused(root).Contains("Kassets/Recovery/journal"), "it is named");
                Check.Equal(before, All(root), "the file");
            });
        }

        static void Write(string root, string text)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(JournalOf(root)));
            File.WriteAllText(JournalOf(root), text);
        }

        public static void a_journal_of_a_later_version_is_left()
        {
            With(root =>
            {
                Write(root, "{\"kassets_recovery\":2}\n{\"later\":true}\n");
                var before = All(root);

                var message = Refused(root);

                Check.That(message.Contains("version 2") && message.Contains("Kassets/Recovery"), message);
                Check.Equal(before, All(root), "the project and the journal");
            });
        }

        const string Time = ",\"at\":\"2026-01-02T03:04:05.0000000Z\"}\n";

        static string Line(string path, string said) => "{\"path\":\"" + path + "\"," + said + Time;

        public static void a_journal_that_the_package_did_not_write_is_refused()
        {
            const string before = "\"before\":\"nothing\"", after = "\"after\":\"nothing\"";
            foreach (var lines in new[]
            {
                "not json\n",
                "{\"path\":\"" + Model + "\"" + Time,
                Line(Model, "\"before\":\"../../1\""),
                Line(Model, after),
                Line(Model, "\"again\":true"),
                Line(Model, before) + Line(Model, before),
                // A step begins when every file of the one before was written.
                Line(Model, before) + Line(Steel, before) + Line(Steel, after) + Line(Mine, before),
            })
                Malformed(lines);
        }

        public static void a_line_without_a_valid_time_is_refused()
        {
            const string before = "\"before\":\"nothing\"", after = "\"after\":\"nothing\"";
            foreach (var time in new[] { "}\n", ",\"at\":5}\n", ",\"at\":\"yesterday\"}\n", ",\"at\":\"2026-01-02T03:04:05.0000000\"}\n", ",\"at\":\"2026-01-02T03:04:05.0000000+01:00\"}\n" })
            {
                Malformed(Line(Model, before).Replace(Time, time));
                Malformed(Line(Model, before) + Line(Model, after).Replace(Time, time));
                Malformed(Line(Model, before) + Line(Model, after) + Line(Model, "\"again\":true").Replace(Time, time));
            }
        }

        static void Malformed(string lines) =>
            With(root =>
            {
                Write(root, "{\"kassets_recovery\":1}\n" + lines);
                var before = All(root);
                Check.That(Refused(root).Contains("line "), lines);
                Check.Equal(before, All(root), "nothing is changed: " + lines);
            });

        public static void a_path_that_leaves_the_project_is_refused()
        {
            foreach (var path in new[] { "", "Assets", "/etc/lamp", "Library/lamp", "Assets/../lamp", "Assets/.. /lamp", "Assets//lamp", "Assets/a\\\\lamp", "Assets/a:lamp", "Assets/link/lamp" })
                With(root =>
                {
                    Directory.CreateDirectory(Path.Combine(root, "elsewhere"));
                    File.WriteAllText(Path.Combine(root, "elsewhere", "lamp"), "somebody's");
                    Directory.CreateSymbolicLink(Path.Combine(root, "Assets", "link"), Path.Combine(root, "elsewhere"));
                    Write(root, "{\"kassets_recovery\":1}\n" + Line(path, "\"before\":\"nothing\""));

                    Check.That(Refused(root).Contains("line 2"), "\"" + path + "\" in a journal");
                    Check.That(File.Exists(Path.Combine(root, "elsewhere", "lamp")), "what is elsewhere stays");
                    Directory.Delete(Path.Combine(root, "Kassets"), true);

                    // The export stops before it writes what could not be put back.
                    try
                    {
                        new Journal(root).Before(path.Replace("\\\\", "\\"));
                    }
                    catch (Build.Error)
                    {
                        Check.That(!Directory.Exists(Path.Combine(root, "Kassets")), "no journal is made");
                        return;
                    }
                    throw new Exception("\"" + path + "\" was taken");
                });
        }
    }
}
