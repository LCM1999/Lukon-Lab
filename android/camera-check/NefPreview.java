package app.lukon.lab.check;

import java.io.File;
import java.io.IOException;
import java.io.RandomAccessFile;
import java.util.ArrayList;
import java.util.List;

/** TIFF 6.0 JPEGInterchangeFormat / Length and TIFF Technical Note 1
 * SubIFDs. Read the largest bounded JPEG in IFD0 or its direct children.
 * No MakerNotes, no camera serial numbers, no decoding of sensor samples. */
final class NefPreview {
    private final RandomAccessFile file;
    private final boolean little;
    private final List<Long> dirs = new ArrayList<>();
    private long bestOffset, bestLength;

    private NefPreview(RandomAccessFile file) throws IOException {
        this.file=file;
        int order=file.readUnsignedShort();
        little=order==0x4949;
        if ((!little && order!=0x4d4d) || word()!=42) throw new IOException("Invalid TIFF");
        dirs.add(number());
    }
    private int word() throws IOException {
        short value=file.readShort();
        return Short.toUnsignedInt(little ? Short.reverseBytes(value) : value);
    }
    private long number() throws IOException {
        int value=file.readInt();
        return Integer.toUnsignedLong(little ? Integer.reverseBytes(value) : value);
    }
    private void inspect(int index) throws IOException {
        file.seek(dirs.get(index));
        int items=word();
        if(items>1024)return;
        long pos=0,length=0;
        for(int i=0;i<items;i++){
            int tag=word(), type=word();
            long count=number(),value=number();
            if(tag==330 && index==0 && dirs.size()==1 && (type==4||type==13) && count>0 && count<=32){
                if(count==1)dirs.add(value);
                else{
                    long next=file.getFilePointer();
                    file.seek(value);
                    for(int j=0;j<count;j++)dirs.add(number());
                    file.seek(next);
                }
            }
            if(type!=4||count!=1)continue;
            if(tag==513)pos=value;
            if(tag==514)length=value;
        }
        if(pos<8 || length<=Math.max(4,bestLength) || length>24*1024*1024 || pos+length>file.length())return;
        file.seek(pos);
        if(file.readUnsignedShort()!=0xffd8)return;
        file.seek(pos+length-2);
        if(file.readUnsignedShort()!=0xffd9)return;
        bestOffset=pos;
        bestLength=length;
    }
    static byte[] read(File input) throws IOException {
        try(RandomAccessFile file=new RandomAccessFile(input,"r")){
            NefPreview preview=new NefPreview(file);
            for(int i=0;i<preview.dirs.size();i++)preview.inspect(i);
            if(preview.bestLength==0)return null;
            byte[] data=new byte[(int)preview.bestLength];
            file.seek(preview.bestOffset);
            file.readFully(data);
            return data;
        }
    }
}
