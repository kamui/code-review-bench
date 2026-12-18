package internal
import ("bytes"; "fmt"; "log"; "os"; "strings"; "testing")
func TestAuditSettings(t *testing.T) {
 var output bytes.Buffer
 logger = log.New(&output, "", 0)
 t.Setenv(envGitHubToken,"offline")
 t.Setenv(envGiteaToken,"offline")
 for _, mode := range []string{"file","plain"} {
  for key, value := range map[string]string{envGitHubOrgs:"alpha,beta",envGiteaBackups:"7"} {
   if mode=="file" {
    path:=t.TempDir()+"/value"
    if err:=os.WriteFile(path,[]byte(value),0600);err!=nil {t.Fatal(err)}
    t.Setenv(key+"_FILE",path)
   } else {
    os.Unsetenv(key+"_FILE")
    t.Setenv(key,value)
   }
  }
  output.Reset()
  displayStartupConfig()
  for _,line:=range strings.Split(output.String(),"\n") {
   if strings.Contains(line,"alpha") || strings.Contains(line,"backups to keep") {fmt.Println(mode,line)}
  }
  fmt.Printf("%s provider arguments orgs=%q retention=%d\n",mode,getOrgsListFromEnvVar(envGitHubOrgs),getBackupsToRetain(envGiteaBackups))
 }
}
