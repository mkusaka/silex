public static class MockFileHandlers {
    public static string Test() {
        if (FileHandlers.Key("note.txt",false)!=".txt" || FileHandlers.Key(".env",false)!="." ||
            FileHandlers.Key("folder.zip",true)!="Folder" || FileHandlers.PackageId("a!foo bar")!=null ||
            FileHandlers.PackageId("test_2!Editor")!=@"shell:AppsFolder\test_2!Editor") throw new Exception();
        int count=0;
        var items = new FileHandlers.Row[] {
            new FileHandlers.Row("one","Viewer",true,delegate {throw new Exception();}),
            new FileHandlers.Row("ONE","Rejected",false,delegate {throw new Exception();}),
            new FileHandlers.Row("two","Editor",false,delegate {count++;}),
            new FileHandlers.Row("three","Invalid\nRow",false,delegate {throw new Exception();})
        };
        string raw = FileHandlers.Choose(items,"");
        if (raw!="1\tViewer\tone\r\n0\tEditor\ttwo\r\n" || count!=0) throw new Exception();
        try {FileHandlers.Choose(items,"missing");throw new Exception();}
        catch (InvalidOperationException) {}
        if (FileHandlers.Choose(items,"two")!="ok" || count!=1) throw new Exception();
        return "ok";
    }
}
