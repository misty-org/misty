#include <jni.h>
#include <stdlib.h>
#include <string.h>

#include "include/misty_office.h"

// Text crosses as bytes, because Java's own C strings aren't UTF-8.
JNIEXPORT jbyteArray JNICALL Java_com_mistysys_office_Engine_call(JNIEnv *env, jobject engine, jbyteArray ask) {
  jsize length = (*env)->GetArrayLength(env, ask);
  char *text = malloc((size_t)length + 1);
  if (!text) return NULL;
  (*env)->GetByteArrayRegion(env, ask, 0, length, (jbyte *)text);
  text[length] = 0;
  char *said = misty_office_call(text);
  free(text);
  if (!said) return NULL;
  jsize size = (jsize)strlen(said);
  jbyteArray answer = (*env)->NewByteArray(env, size);
  if (answer) (*env)->SetByteArrayRegion(env, answer, 0, size, (const jbyte *)said);
  misty_office_free(said);
  return answer;
}
