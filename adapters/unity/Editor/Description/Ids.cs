// SPDX-License-Identifier: MIT
using System;
using System.Linq;
using System.Security.Cryptography;
using System.Text;

namespace Kassets
{
    // The guid of each file, and the fileID of each object, that the package makes, derived from
    // identities: two clones that export the same new model make the same files (docs/unity.md).
    public static class Ids
    {
        // kind: model, picture, material, metal (the picture made for a material), pieces, base, variant, folder.
        public static string Guid(string kind, string identity)
        {
            using (var md5 = MD5.Create())
                return string.Concat(md5.ComputeHash(Encoding.UTF8.GetBytes("kassets guid\n" + kind + "\n" + identity)).Select(b => b.ToString("x2")));
        }

        // The high bits keep it away from the small ids that Unity gives itself.
        public static long FileId(string owner, string identity, string what)
        {
            using (var md5 = MD5.Create())
            {
                var hash = md5.ComputeHash(Encoding.UTF8.GetBytes("kassets fileID\n" + owner + "\n" + identity + "\n" + what));
                return (long)(BitConverter.ToUInt64(hash, 0) & 0x7FFFFFFFFFFFFFFFUL) | 0x1000000000000000L;
            }
        }

        // What Unity gives an object of a nested prefab, a stripped object in the file: the id of its
        // instance and that of the object in the source, mixed. Measured in 6000.7 (docs/unity.md).
        public static long Stripped(long instance, long source) => (instance ^ source) & 0x7FFFFFFFFFFFFFFFL;
    }
}
