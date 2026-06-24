/*
 * Copyright (C) 2024 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package android.aconfig.storage;

import java.nio.ByteBuffer;

@android.ravenwood.annotation.RavenwoodKeepWholeClass
public class FlagValueList {

    private Header mHeader;
    private ByteBufferReader mReader;

    public static FlagValueList fromBytes(ByteBuffer bytes) {
        FlagValueList flagValueList = new FlagValueList();
        flagValueList.mReader = new ByteBufferReader(bytes);
        flagValueList.mHeader = Header.fromBytes(flagValueList.mReader);
        return flagValueList;
    }

    public boolean getBoolean(int index) {
        if (index < 0 || index >= mHeader.mNumBooleanFlags) {
            throw new AconfigStorageException("Flag value offset goes beyond the end of the boolean section.");
        }
        return mReader.readByte(mHeader.mBooleanValueOffset + index) == 1;
    }

    public long getInt64(int index) {
        if (mHeader.mVersion < 4) {
            throw new AconfigStorageException("Integer flags are not supported in storage files prior to version 4");
        }
        if (index < 0 || index >= mHeader.mNumInt64Flags) {
            throw new AconfigStorageException("Flag value offset goes beyond the end of the int section.");
        }
        return mReader.readLong(mHeader.mInt64ValueOffset + index * 8);
    }

    public Header getHeader() {
        return mHeader;
    }

    public int size() {
        return mHeader.mNumBooleanFlags + mHeader.mNumInt64Flags;
    }

    public static class Header {

        private int mVersion;
        private String mContainer;
        private FileType mFileType;
        private int mFileSize;
        private int mNumBooleanFlags;
        private int mBooleanValueOffset;
        private int mNumInt64Flags;
        private int mInt64ValueOffset;

        public static Header fromBytes(ByteBufferReader reader) {
            Header header = new Header();
            header.mVersion = reader.readInt();
            header.mContainer = reader.readString();
            header.mFileType = FileType.fromInt(reader.readByte());
            header.mFileSize = reader.readInt();
            header.mNumBooleanFlags = reader.readInt();
            header.mBooleanValueOffset = reader.readInt();

            if (header.mVersion >= 4) {
                header.mNumInt64Flags = reader.readInt();
                header.mInt64ValueOffset = reader.readInt();
            }

            if (header.mFileType != FileType.FLAG_VAL) {
                throw new AconfigStorageException("binary file is not a flag value file");
            }

            return header;
        }

        public int getVersion() {
            return mVersion;
        }

        public String getContainer() {
            return mContainer;
        }

        public FileType getFileType() {
            return mFileType;
        }

        public int getFileSize() {
            return mFileSize;
        }

        public int getNumFlags() {
            return mNumBooleanFlags + mNumInt64Flags;
        }

        public int getNumBooleanFlags() {
            return mNumBooleanFlags;
        }

        public int getNumInt64Flags() {
            return mNumInt64Flags;
        }

        public int getBooleanValueOffset() {
            return mBooleanValueOffset;
        }

        public int getInt64ValueOffset() {
            return mInt64ValueOffset;
        }
    }
}
