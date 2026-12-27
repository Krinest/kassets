// SPDX-License-Identifier: MIT
using System;
using System.IO;
using System.Linq;

namespace Kassets.Tests
{
    public static class CopiesTests
    {
        static void InFolder(Action<string> test)
        {
            var dir = Path.Combine(Path.GetTempPath(), "kassets-" + Guid.NewGuid());
            Directory.CreateDirectory(dir);
            try { test(dir); }
            finally { Directory.Delete(dir, true); }
        }

        public static void a_failed_import_puts_back_each_file_it_wrote()
        {
            InFolder(dir =>
            {
                string F(string name) => Path.Combine(dir, name);
                File.WriteAllText(F("row.prefab"), "row");
                File.WriteAllText(F("street.prefab"), "street");
                File.WriteAllText(F("untouched.prefab"), "untouched");
                var copies = new Copies(F("copies"));
                copies.Before(F("row.prefab"));
                File.WriteAllText(F("row.prefab"), "row, changed");
                copies.Before(F("lamp.prefab"));
                File.WriteAllText(F("lamp.prefab"), "lamp");
                copies.Before(F("street.prefab"));
                // The street is half written, and can no longer be written at all.
                File.Delete(F("street.prefab"));
                Directory.CreateDirectory(F("street.prefab"));

                var failed = copies.PutBack(File.Delete);
                Check.Equal("row", File.ReadAllText(F("row.prefab")), "the row, written before the street, is put back");
                Check.That(!File.Exists(F("lamp.prefab")), "what was made is still there");
                Check.Equal("untouched", File.ReadAllText(F("untouched.prefab")), "a file that was not written");
                Check.Equal(1, failed.Count, string.Join("|", failed));
                Check.That(failed[0].StartsWith(F("street.prefab") + " cannot be put back"), "what is said: " + failed[0]);
                var copy = failed[0].Substring(failed[0].LastIndexOf(" in ", StringComparison.Ordinal) + 4);
                Check.Equal("street", File.ReadAllText(copy), "its copy is where it is said to be");
            });
        }

        public static void copies_that_were_all_put_back_are_taken_away()
        {
            InFolder(dir =>
            {
                var file = Path.Combine(dir, "row.prefab");
                File.WriteAllText(file, "row");
                var copies = new Copies(Path.Combine(dir, "copies"));
                copies.Before(file);
                copies.Before(file);
                File.WriteAllText(file, "changed");
                Check.Equal(0, copies.PutBack(File.Delete).Count, "a file is not put back");
                Check.Equal("row", File.ReadAllText(file), "the row");
                Check.That(!Directory.Exists(Path.Combine(dir, "copies")), "the copies stay");
                Check.Equal(1, copies.Written().Count(), "the same file twice");
            });
        }
    }
}
